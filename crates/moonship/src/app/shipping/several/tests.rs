//! What the panel says and does of a row with several repositories, by what
//! its computer tells (`tests/repositories/told.json`).
use super::super::tests::{file, files_of, programs_of, state, work};
use super::*;
use crate::app::projects::told;
use crate::app::renderer::{Align, Mark};
use crate::app::theme::{DARK, LIGHT, OLED, Theme};

const WEB: &str = "00000000000000000000000000000003";
const SERVER: &str = "00000000000000000000000000000004";

/// One that was read whole.
fn whole(row: &str, id: &str, changes: &[(&str, &str)]) -> Work {
    let mut work = work(state(changes), None);
    (work.row, work.id) = (row.into(), id.into());
    work
}

/// The panel of a row with these repositories, as the light read tells them,
/// before any was read whole but the chosen one.
fn panel_of(row: &str, ones: Vec<Repository>, light: Light, chosen: &[(&str, &str)]) -> Shipping {
    let mut several = Several::new(Connection::default(), row.into(), Instant::now());
    several.follow(ones);
    several.hear(Ok(light));
    several.shown = true;
    let id = several.chosen.clone();
    let mut panel = Shipping { several: vec![several], front: true, ..Shipping::default() };
    read_whole(&mut panel, &id, chosen);
    panel
}

/// Another of them was read whole.
fn read_whole(panel: &mut Shipping, id: &str, changes: &[(&str, &str)]) {
    let several = &panel.several[0];
    let work = Work { connection: several.connection.clone(), ..whole(&several.row, id, changes) };
    panel.works.push(work);
}

/// The same of a row of the example that all of Moonship's tests read.
fn panel(shape: &str, chosen: &[(&str, &str)]) -> Shipping {
    let body = told::changes(shape);
    let row = text(&read(body).unwrap(), "workspace").unwrap();
    let ones = told::rows(shape).into_iter().find(|ws| ws.id == row).unwrap().repositories;
    panel_of(&row, ones, Light::parse(body, &row).unwrap(), chosen)
}

/// Three files of `web`, two of them staged, as the example counts them.
fn three() -> String {
    files_of(&[file("src/app.rs", 'M', true, false), file("src/lib.rs", 'M', true, false), file("notes.md", 'A', false, true)])
}

fn web(files: &str) -> Vec<(&str, &str)> {
    vec![("branch", "\"ms/fix\""), ("next", "\"commit\""), ("files", "3"), ("added", "42"), ("removed", "7"), ("changes", files)]
}

/// Repositories by their names, each with so many changed files.
fn many(names: &[(&str, usize)]) -> (Vec<Repository>, Light) {
    let one = |(at, (name, files)): (usize, &(&str, usize))| {
        let id = format!("{at:032x}");
        let short = scene::short(name, names.iter().map(|(name, _)| *name));
        let of = Repository { id: id.clone(), name: (*name).into(), short, at: ".".into(), folder: format!("/home/dev/{name}"), source: format!("/home/dev/{name}"), branch: "main".into(), missing: false };
        (of, (id, Brief { branch: "main".into(), files: *files, staged: *files, lines: (*files * 4, *files), complete: true, ..Brief::default() }))
    };
    let (ones, briefs) = names.iter().enumerate().map(one).unzip();
    (ones, Light { briefs, found: 0 })
}

fn look(width: i32, scale: f64) -> Seeing {
    let px = |points: f64| (points * scale) as i32;
    Seeing { area: Rect { x: px(1000.), y: px(46.), width: px(f64::from(width)), height: px(620.) }, of: String::new(), scale, step: 3, now: 400, front: None, file: None, older: None, writer: None, agent: None }
}

fn words(shipping: &Shipping, width: i32) -> String {
    shipping.scene(&look(width, 2.), &OLED).words
}

#[test]
fn a_file_an_answer_names_is_looked_for_in_its_own_repository_also_before_that_was_read() {
    let mut panel = panel("beside", &web(&three()));
    assert_eq!([panel.changed(WEB, "src/app.rs"), panel.changed(WEB, "src/gone.rs")], [Some("src/app.rs".into()), None]);
    // Nothing is changed in the server, as the light read told.
    assert_eq!(panel.changed(SERVER, "src/auth.rs"), None);
    // Told of some, which they are is known once it was read whole.
    panel.several[0].ones[1].brief.as_mut().unwrap().files = 1;
    assert_eq!(panel.changed(SERVER, "src/auth.rs"), Some("src/auth.rs".into()));
    read_whole(&mut panel, SERVER, &web(&files_of(&[file("notes.md", 'M', false, true)])));
    assert_eq!([panel.changed(SERVER, "src/auth.rs"), panel.changed(SERVER, "notes.md")], [None, Some("notes.md".into())]);
}

/// What a line of the scene says after its name and its place.
#[track_caller]
fn said<'a>(words: &'a str, name: &str) -> &'a str {
    let line = words.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(' ')).unwrap_or_else(|| panic!("no {name} in {words}"));
    line.splitn(5, ' ').nth(4).unwrap_or_default()
}

#[test]
fn a_light_read_says_what_waits_in_each() {
    let of = |shape: &str| {
        let panel = panel(shape, &[]);
        let told = |one: &One| {
            let brief = one.brief.as_ref().unwrap();
            let pull = brief.pull.as_ref().map(|pull| format!("#{} {}", pull.number, pull.words())).unwrap_or_default();
            (one.of.name.clone(), brief.files, brief.staged, brief.waiting().map(|(words, _)| words).unwrap_or_default(), pull)
        };
        panel.several[0].ones.iter().map(told).collect::<Vec<_>>()
    };
    let one = |name: &str, files: usize, staged: usize, waits: &str, pull: &str| (name.to_owned(), files, staged, waits.to_owned(), pull.to_owned());
    assert_eq!(of("beside"), [one("web", 3, 2, "", "#12 Checks passed"), one("server", 0, 0, "1 commit to push", "#8 Checks failing")]);
    assert_eq!(of("inside a folder"), [one("api", 2, 0, "2 conflicts", ""), one("web", 0, 0, "", "")]);
    assert_eq!(of("inside a repository"), [one("app", 0, 0, "", ""), one("engine", 1, 1, "", ""), one("site", 0, 0, "", "")]);
    // Its own programs wait for a yes: that is said where there is anything
    // to commit.
    let waits = Brief { files: 1, waits: true, ahead: 2, ..Brief::default() };
    assert_eq!((waits.waiting(), Brief { files: 0, ..waits.clone() }.waiting()), (Some(("Waits for your Allow".into(), Holds::Up)), Some(("2 commits to push".into(), Holds::Nothing))));
    // What the computer says of that is no reason beside its name.
    let body = told::changes("beside").replacen(r#""problem":""}"#, r#""problem":"This repository’s own Git settings run programs.","allow":true}"#, 2);
    let row = text(&read(&body).unwrap(), "workspace").unwrap();
    let light = Light::parse(&body, &row).unwrap();
    assert_eq!(light.briefs.iter().map(|(_, brief)| (brief.waits, brief.problem.as_str())).collect::<Vec<_>>(), [(true, ""), (true, "")]);
    // An answer about another row is none.
    assert_eq!(Light::parse(told::changes("beside"), SERVER), None);
}

#[test]
fn a_whole_read_says_in_a_heading_what_the_light_read_said() {
    let files = three();
    let whole = whole(WEB, WEB, &web(&files));
    let light = &panel("beside", &[]).several[0].ones[0].brief.clone().unwrap();
    let brief = Brief::of(whole.state.as_ref().unwrap(), Some(light));
    // The pull request is the light read's: no whole read asked GitHub.
    assert_eq!((brief.pull.as_ref().map(|pull| pull.number), brief.files, brief.staged, brief.lines), (Some(12), 3, 2, (42, 7)));
    assert!(light.counts_as(&brief));
    // Nor is there another word for one without a remote.
    let reason = crate::json::quoted(review::ship::NO_ORIGIN);
    let alone = |more: &[(&str, &str)]| Brief::of(&state(&[&[("next", "\"none\""), ("reason", &*reason), ("ahead", "1")], more].concat()), None);
    let light = Light::parse(&told::changes("beside").replace(r#""ahead":1,"#, r#""ahead":0,"#).replace(r#""problem":"""#, &format!(r#""problem":"{}""#, projects::ONLY_HERE)), WEB).unwrap();
    let brief = alone(&[("remoteless", "true")]);
    assert_eq!((brief.problem.as_str(), brief.ahead, brief.plain()), ("Only on this computer", 0, false));
    assert_eq!((light.briefs[1].1.problem.as_str(), light.briefs[1].1.ahead), ("Only on this computer", 0));
    assert_eq!(alone(&[]).problem, "");
}

#[test]
fn the_first_with_changes_is_chosen_and_where_there_is_none_the_projects_own() {
    let chosen = |shape: &str| {
        let panel = panel(shape, &[]);
        let several = &panel.several[0];
        several.name(&several.chosen)
    };
    assert_eq!([chosen("beside"), chosen("inside a folder"), chosen("inside a repository")], ["web", "api", "engine"]);
    let (ones, light) = many(&[("web", 0), ("server", 0)]);
    assert_eq!(panel_of("row", ones, light, &[]).several[0].chosen, format!("{:032x}", 0));
    // What changes later takes the choice from nobody.
    let mut several = panel("beside", &[]).several.remove(0);
    several.turn(SERVER);
    several.hear(Ok(Light::parse(told::changes("beside"), WEB).unwrap()));
    assert_eq!(several.chosen, SERVER);
}

#[test]
fn the_button_and_what_is_over_the_list_name_the_chosen_one() {
    let files = three();
    let panel = panel("beside", &web(&files));
    let words = words(&panel, 360);
    assert_eq!(said(&words, "ship next"), "Commit 2 Files in web");
    assert_eq!(said(&words, "ship-repository 0"), "web, chosen, 3 files, #12 Checks passed, 42 added, 7 removed | open");
    assert_eq!(said(&words, "ship-repository 1"), "server, No changes, 1 commit to push, #8 Checks failing");
    // The files stand under their name once, in their own order.
    assert_eq!([said(&words, "ship-file 0"), said(&words, "ship-box 0")], ["M src/app.rs +3 −1", "on"]);
    assert_eq!(said(&words, "ship group"), "Commits since main in web 1 | Open Diff");
}

/// One fact has one color, that of the same words in the list of workspaces:
/// a conflict is red, and amber is what waits for Git or for a yes.
#[test]
fn a_conflict_is_red_beside_a_name_and_what_waits_is_amber() {
    let ink = |brief: Brief, words: &str, theme: &Theme| {
        let (ones, mut light) = many(&[("web", 1), ("server", 1)]);
        light.briefs[1].1 = Brief { branch: "main".into(), files: 1, complete: true, ..brief };
        let panel = panel_of("row", ones, light, &[]);
        let scene = panel.scene(&look(520, 2.), theme);
        let drawn = scene.marks.iter().find_map(|mark| match mark {
            Mark::Label { text, color, .. } if text.as_ref() == words => Some(*color),
            _ => None,
        });
        drawn.unwrap_or_else(|| panic!("no {words:?} in {}", scene.words))
    };
    for theme in [&OLED, &DARK, &LIGHT] {
        let merging = |conflicts| Brief { conflicts, paused: Some(Operation::Merge), ..Brief::default() };
        assert_eq!([ink(merging(1), "1 conflict", theme), ink(merging(2), "2 conflicts", theme)], [theme.status_label("error"); 2]);
        let allow = Brief { waits: true, ..Brief::default() };
        assert_eq!([ink(merging(0), "Merging", theme), ink(allow, "Waits for your Allow", theme)], [theme.status_label("blocked"); 2]);
        assert_eq!(ink(Brief { ahead: 1, ..Brief::default() }, "1 commit to push", theme), theme.chrome.secondary);
    }
}

/// The light read and the list of projects are asked for apart from each
/// other: where they do not say the same of a folder the list is read anew,
/// once for each time that comes about.
#[test]
fn the_list_is_read_anew_once_for_a_folder_that_goes_or_comes_back() {
    let (ones, light) = many(&[("web", 1), ("server", 1)]);
    let mut panel = panel_of("row", ones, light, &[("branch", "\"main\"")]);
    let hears = |panel: &mut Shipping, gone: bool| {
        let mut light = many(&[("web", 1), ("server", 1)]).1;
        if gone {
            light.briefs[1].1 = Brief { problem: GONE.into(), ..Brief::default() };
        }
        panel.several[0].hear(Ok(light));
        panel.list_behind()
    };
    let lists = |panel: &mut Shipping, missing: bool| {
        let mut ones = many(&[("web", 1), ("server", 1)]).0;
        ones[1].missing = missing;
        panel.several[0].follow(ones)
    };
    assert!(!hears(&mut panel, false));
    assert_eq!([hears(&mut panel, true), hears(&mut panel, true)], [true, false]);
    // What is read of a folder without Git takes nothing back.
    panel.several[0].learn(&format!("{:032x}", 1), (7, 0), &State::blank(false));
    assert!(!hears(&mut panel, true) && lists(&mut panel, true) && !hears(&mut panel, true));
    // It is back before the list was asked again, and that says it is gone.
    assert!(hears(&mut panel, false) && !hears(&mut panel, false));
    assert!(lists(&mut panel, false) && !hears(&mut panel, false));
    assert!(lists(&mut panel, true) && hears(&mut panel, false));
}

/// What was counted in a repository goes as soon as anything finds its folder
/// gone: a whole read that fails has the light read asked at once, once for
/// each time it does, and the list of projects alone is enough. Back again it
/// is counted anew.
#[test]
fn what_was_counted_in_a_repository_goes_with_its_folder() {
    let (ones, light) = many(&[("web", 1), ("server", 2)]);
    let mut panel = panel_of("row", ones.clone(), light, &[("branch", "\"main\"")]);
    let server = ones[1].id.clone();
    let files = files_of(&[file("notes.md", 'A', false, true), file("src/draw.rs", 'M', false, true)]);
    read_whole(&mut panel, &server, &[("branch", "\"main\""), ("next", "\"commit\""), ("files", "2"), ("added", "2"), ("changes", &files)]);
    panel.turn_to(&server, Instant::now());
    let heading = |panel: &Shipping| said(&words(panel, 360), "ship-repository 1").to_owned();
    assert_eq!(heading(&panel), "server, chosen, 2 files, 2 added | open");
    // Whether the light read is asked for as things stand, and is asked then.
    let asks = |panel: &mut Shipping| {
        let (several, now) = (&mut panel.several[0], Instant::now());
        several.learn_from(&panel.works);
        let wants = several.clock.wants(Look::Here, now);
        several.clock.asked(Look::Here, now);
        wants
    };
    assert!(!asks(&mut panel));
    panel.works[0].unread = Some("This workspace folder moved or is unavailable.".into());
    assert_eq!([asks(&mut panel), asks(&mut panel)], [true, false]);
    panel.works[0].unread = None;
    assert!(!asks(&mut panel));
    let lists = |panel: &mut Shipping, missing: bool| {
        let mut told = ones.clone();
        told[1].missing = missing;
        panel.several[0].follow(told);
    };
    lists(&mut panel, true);
    assert_eq!(heading(&panel), "server, chosen");
    assert!(words(&panel, 360).contains("server: Its folder is not there."), "{}", words(&panel, 360));
    assert!(asks(&mut panel) && !panel.has_files(&server));
    lists(&mut panel, false);
    assert!(asks(&mut panel) && panel.several[0].ones[1].there());
    // The light read had it so before the list did: it is not asked again.
    let mut light = many(&[("web", 1), ("server", 2)]).1;
    light.briefs[1].1 = Brief::without_folder();
    panel.several[0].hear(Ok(light));
    lists(&mut panel, true);
    assert!(!asks(&mut panel));
}

/// The light read asks no server. A pull request that was opened just now,
/// which GitHub tells once Git has answered, stays at its repository's name as
/// another one is chosen, though the computer has not noted it yet; what it
/// notes later is taken, and nothing of a pull request goes along to another
/// branch.
#[test]
fn a_pull_request_that_was_just_opened_stays_at_its_name() {
    let (ones, light) = many(&[("web", 0), ("server", 0)]);
    let mut panel = panel_of("row", ones, light, &[("branch", "\"main\"")]);
    let sees = |panel: &mut Shipping, looks: (u64, u64), standing: &str, checks: &str| {
        let pull = format!(r#"{{"number":128,"title":"Keep people signed in","url":"https://github.com/acme/web/pull/128","state":"{standing}","checks":"{checks}"}}"#);
        panel.several[0].learn(&format!("{:032x}", 0), looks, &state(&[("branch", "\"main\""), ("checked", "true"), ("next", "\"view\""), ("pr", &pull)]));
    };
    let hears = |panel: &mut Shipping, branch: &str, noted: Option<(&str, &str)>| {
        let mut light = many(&[("web", 0), ("server", 0)]).1;
        let pull = noted.map(|(state, checks)| PullMark { number: 128, state: state.into(), checks: checks.into(), ..PullMark::default() });
        light.briefs[0].1 = Brief { branch: branch.into(), pull, ..light.briefs[0].1.clone() };
        panel.several[0].hear(Ok(light));
        let brief = panel.several[0].ones[0].brief.clone().unwrap();
        brief.pull.map(|pull| pull.words()).unwrap_or_default()
    };
    panel.several[0].learn(&format!("{:032x}", 0), (7, 0), &state(&[("branch", "\"main\""), ("next", "\"push\"")]));
    assert_eq!(hears(&mut panel, "main", None), "");
    sees(&mut panel, (7, 1), "open", "passing");
    let server = format!("{:032x}", 1);
    read_whole(&mut panel, &server, &[("branch", "\"main\"")]);
    panel.turn_to(&server, Instant::now());
    assert_eq!([hears(&mut panel, "main", None), hears(&mut panel, "main", None)], ["Checks passed"; 2]);
    assert_eq!(said(&words(&panel, 360), "ship-repository 0"), "web, #128 Checks passed");
    // The computer looks at them too, from time to time. What a person sees
    // here between two looks is newer.
    let noted = Some(("open", "running"));
    assert_eq!([hears(&mut panel, "main", noted), hears(&mut panel, "main", noted)], ["Checks running"; 2]);
    sees(&mut panel, (8, 1), "closed", "");
    assert_eq!([hears(&mut panel, "main", noted), hears(&mut panel, "main", Some(("merged", "")))], ["Closed", "Merged"]);
    sees(&mut panel, (9, 1), "open", "passing");
    assert_eq!([hears(&mut panel, "topic", None), hears(&mut panel, "main", None)], [""; 2]);
}

/// With nothing changed anywhere that is said once, over the button: not by
/// it again, nor at each name. What waits all the same stands there.
#[test]
fn that_nothing_changed_is_said_once_for_all() {
    let quiet = |why: &str| {
        let (ones, light) = many(&[("web", 0), ("server", 0)]);
        let panel = panel_of("row", ones, light, &[("branch", "\"main\""), ("next", "\"commit\""), ("why", &format!("\"{why}\""))]);
        words(&panel, 360)
    };
    for (why, reason) in [("Nothing to commit.", None), ("Nothing to commit. Everything is pushed.", Some("web: Everything is pushed.")), ("Nothing to commit. This repository has no remote.", Some("web: This repository has no remote."))] {
        let words = quiet(why);
        assert_eq!(said(&words, "ship empty"), "No changes since the last commit.");
        assert_eq!(words.lines().find_map(|line| line.strip_prefix("ship reason ")).map(|line| line.splitn(5, ' ').nth(4).unwrap()), reason, "{words}");
        assert_eq!([said(&words, "ship-repository 0"), said(&words, "ship-repository 1")], ["web, chosen", "server"]);
    }
    // With nothing under it the button stands over the names, as one does
    // that has something to do.
    let top = |words: &str| {
        let line = words.lines().find_map(|line| line.strip_prefix("ship next ")).unwrap();
        line.split(' ').nth(1).unwrap().parse::<i32>().unwrap()
    };
    let (ones, light) = many(&[("web", 0), ("server", 0)]);
    let push = panel_of("row", ones, light, &[("next", "\"push\""), ("ahead", "1")]);
    assert_eq!(top(&quiet("Nothing to commit.")), top(&words(&push, 360)));
    // Where another has changes each says what is so of it.
    let (ones, light) = many(&[("web", 0), ("server", 2)]);
    let mut panel = panel_of("row", ones, light, &[("branch", "\"main\""), ("next", "\"commit\""), ("files", "2"), ("changes", &files_of(&[file("a.rs", 'M', false, true), file("b.rs", 'M', false, true)]))]);
    let web = format!("{:032x}", 0);
    read_whole(&mut panel, &web, &[("branch", "\"main\""), ("next", "\"commit\""), ("why", "\"Nothing to commit.\"")]);
    panel.turn_to(&web, Instant::now());
    let words = words(&panel, 360);
    assert_eq!([said(&words, "ship empty"), said(&words, "ship-repository 0")], ["No changes in web.", "web, chosen, No changes"]);
    assert!(!words.contains("Nothing to commit."), "{words}");
}

/// Whose own programs wait for a yes, and whose have it, is said by name:
/// what would run is shown before anybody can say yes to it.
#[test]
fn a_repositorys_own_programs_are_allowed_by_its_name() {
    let (files, waits) = (three(), programs_of(false));
    let allowed = waits.replace(r#""allowed":false"#, r#""allowed":true"#);
    let of = |name: &str, programs: &str, width: i32| {
        let (ones, light) = many(&[(name, 3), ("docs", 0)]);
        let panel = panel_of("row", ones, light, &[("next", "\"commit\""), ("changes", &files), ("programs", programs)]);
        panel.scene(&look(width, 2.), &OLED)
    };
    for width in [304, 360, 520] {
        let scene = of("server", &waits, width);
        assert_eq!([said(&scene.words, "ship banner"), said(&scene.words, "ship allow")], ["server: own Git hooks", "Allow…"]);
        assert!(scene.place(Action::Allow).is_none() && scene.place(Action::Details).is_some(), "{}", scene.words);
        // A long one is there as far as it is written anywhere, whatever has
        // no room beside it.
        let scene = of("customer-notifications-service", &waits, width);
        assert!(said(&scene.words, "ship banner").starts_with(&scene::short("customer-notifications-service", [])), "{}", scene.words);
    }
    let scene = of("server", &allowed, 304);
    assert_eq!([said(&scene.words, "ship programs-allowed"), said(&scene.words, "ship kept")], ["Allowed for server.", "Moonship runs server’s own Git hooks as Git does."]);
    assert!(scene.place(Action::Disallow).is_some());
}

#[test]
fn those_with_changes_stand_first_and_many_without_are_one_row() {
    let (ones, light) = many(&[("a", 0), ("b", 2), ("c", 0), ("d", 0), ("e", 1), ("f", 0), ("g", 0)]);
    let two = files_of(&[file("one", 'M', true, false), file("two", 'M', true, false)]);
    let mut panel = panel_of("row", ones, light, &[("changes", &two)]);
    let order = |panel: &Shipping| panel.several[0].order(&panel.briefs(&panel.several[0]));
    assert_eq!(order(&panel), Order { changed: vec![1, 4], quiet: vec![], folded: 5 });
    assert_eq!(said(&words(&panel, 360), "ship quiet"), "5 more without changes");
    // A press on that row shows each in one of its own.
    panel.show_quiet();
    assert_eq!(order(&panel), Order { changed: vec![1, 4], quiet: vec![0, 2, 3, 5, 6], folded: 0 });
    // One with a commit to push is never among those in one row.
    let of = |names: &[(&str, usize)]| {
        let (ones, mut light) = many(names);
        light.briefs[4].1.ahead = 1;
        panel_of("row", ones, light, &[("changes", &two)])
    };
    let mut panel = of(&[("a", 0), ("b", 2), ("c", 0), ("d", 0), ("e", 0), ("f", 0)]);
    assert_eq!(order(&panel), Order { changed: vec![1], quiet: vec![4], folded: 4 });
    panel.show_quiet();
    assert_eq!(order(&panel), Order { changed: vec![1], quiet: vec![4, 0, 2, 3, 5], folded: 0 });
    // Three have a row each from the start, in their own order, which a push
    // leaves as it is.
    let mut panel = of(&[("a", 0), ("b", 2), ("c", 0), ("d", 0), ("e", 0)]);
    let all = || Order { changed: vec![1], quiet: vec![0, 2, 3, 4], folded: 0 };
    assert_eq!(order(&panel), all());
    panel.several[0].ones[4].brief.as_mut().unwrap().ahead = 0;
    assert_eq!(order(&panel), Order { changed: vec![1], quiet: vec![], folded: 4 });
    panel.several[0].ones[0].brief.as_mut().unwrap().ahead = 1;
    assert_eq!(order(&panel), all());
}

#[test]
fn few_with_changes_stand_open_and_of_many_the_chosen_one_alone() {
    let open = |count: usize| {
        let names: Vec<String> = (0..count).map(|n| format!("r{n}")).collect();
        let (ones, light) = many(&names.iter().map(|name| (name.as_str(), 1)).collect::<Vec<_>>());
        let panel = panel_of("row", ones, light, &[]);
        (0..count).filter(|at| panel.several[0].opened(*at)).collect::<Vec<_>>()
    };
    assert_eq!((open(4), open(5)), (vec![0, 1, 2, 3], vec![0]));
    // One more that changes folds nothing that stands open, and a choice
    // neither.
    let (ones, light) = many(&[("a", 1), ("b", 1), ("c", 1), ("d", 1), ("e", 0)]);
    let mut several = panel_of("row", ones, light, &[]).several.remove(0);
    several.hear(Ok(many(&[("a", 1), ("b", 1), ("c", 1), ("d", 1), ("e", 1)]).1));
    several.turn(&format!("{:032x}", 4));
    assert_eq!((0..5).filter(|at| several.opened(*at)).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
}

#[test]
fn a_row_keeps_its_place_whatever_comes_over_it() {
    let at = |top: i32| move |key: &Key| (*key == Key::Quiet).then_some((top, 60));
    let keeps = |pressed: bool| Stand::Keeps { key: Key::Quiet, at: 500., scroll: 100., pressed };
    // The list begins at 300 in the panel; the row was 200 under that.
    assert_eq!(keeps(false).scroll(at(300), 300., 400., 1000.), 100.);
    assert_eq!(keeps(false).scroll(at(380), 300., 400., 1000.), 180.);
    // Never further than the list goes, unless it was pressed there.
    assert_eq!((keeps(false).scroll(at(120), 300., 400., 1000.), keeps(true).scroll(at(120), 300., 400., 1000.)), (0., -80.));
    // One that is gone leaves the list where it was.
    assert_eq!(keeps(true).scroll(|_| None, 300., 400., 1000.), 100.);
    // One chosen by itself comes in sight with what is under it.
    let shows = Stand::Shows("a".into());
    assert_eq!(shows.scroll(|_| Some((900, 60)), 300., 400., 1000.), 680.);
    assert_eq!(shows.scroll(|_| Some((100, 60)), 300., 400., 1000.), 0.);
}

#[test]
fn a_choice_moves_nothing_in_the_list_and_the_button_waits_a_moment() {
    let files = three();
    let mut panel = panel("beside", &web(&files));
    read_whole(&mut panel, SERVER, &[("branch", "\"ms/fix\""), ("next", "\"push\""), ("ahead", "1"), ("commits", "null")]);
    let look = look(360, 2.);
    let before = {
        panel.draw(&look, &LIGHT, &mut Vec::new());
        panel.scene(&look, &LIGHT)
    };
    assert!(panel.takes_press());
    panel.turn_to(SERVER, Instant::now());
    panel.draw(&look, &LIGHT, &mut Vec::new());
    let after = panel.scene(&look, &LIGHT);
    assert_eq!(said(&after.words, "ship next"), "Push Branch in server");
    let place = |scene: &Scene, name: &str| scene.words.lines().find_map(|line| line.strip_prefix(name)).unwrap().split(' ').skip(1).take(4).map(str::to_owned).collect::<Vec<_>>();
    for name in ["ship-repository 0", "ship-repository 1", "ship next"] {
        assert_eq!(place(&before, name), place(&after, name), "{name}");
    }
    // The name on the button is new: a press meant for the other is none.
    assert!(!panel.takes_press());
    panel.named.borrow_mut().as_mut().unwrap().since = Instant::now().checked_sub(NAMED);
    assert!(panel.takes_press());
}

/// What can be done with all of one comes up under a pointer that moves to
/// its name, and never under a press on it.
#[test]
fn a_press_on_a_name_brings_up_nothing_under_it() {
    let mut panel = panel("beside", &web(&three()));
    let links = |panel: &Shipping| words(panel, 360).lines().filter(|line| ["ship-stage-all 0 ", "ship-open-diff 0 "].iter().any(|link| line.starts_with(link))).count();
    let name = Some(On { action: Action::Choose, of: Some(0) });
    panel.held = name;
    assert_eq!(links(&panel), 0);
    panel.hover = name;
    assert_eq!(links(&panel), 2);
}

/// A commit that goes while its person is in another repository says so
/// there, and moves the choice neither then nor once it is chosen again. One
/// that was pushed too says that, as it is what happened last.
#[test]
fn a_commit_that_goes_elsewhere_takes_nobody_from_where_they_are() {
    let now = Instant::now();
    let (ones, light) = many(&[("web", 0), ("server", 2)]);
    let [web_id, server_id] = [0, 1].map(|at| format!("{at:032x}"));
    let mut panel = panel_of("row", ones, light, &web(&three()));
    read_whole(&mut panel, &web_id, &[]);
    let went = |panel: &mut Shipping, pushed: bool| {
        let work = panel.work_of_mut(&web_id).unwrap();
        (work.leaves_none, work.looks, work.pushed) = (Some(work.looks), work.looks + 1, pushed);
    };
    assert_eq!(panel.chosen(), Some(server_id.as_str()));
    for (pushed, says) in [(true, "Pushed web."), (false, "Committed in web.")] {
        went(&mut panel, pushed);
        assert!(panel.move_on(now));
        assert_eq!((panel.chosen(), panel.several[0].said.as_deref()), (Some(server_id.as_str()), Some(says)));
    }
    panel.turn_to(&web_id, now);
    assert!(!panel.move_on(now));
    assert_eq!((panel.chosen(), panel.several[0].said.as_deref()), (Some(web_id.as_str()), None));
    // In the one that is chosen it goes on to the next.
    for (pushed, says) in [(false, "Committed in web."), (true, "Pushed web.")] {
        panel.turn_to(&web_id, now);
        went(&mut panel, pushed);
        assert!(panel.move_on(now));
        assert_eq!((panel.chosen(), panel.several[0].said.as_deref()), (Some(server_id.as_str()), Some(says)));
    }
}

#[test]
fn a_step_for_all_names_two_and_counts_more() {
    let says = |names: &[(&str, usize)], ahead: usize| {
        let (ones, mut light) = many(names);
        light.briefs.iter_mut().for_each(|(_, brief)| brief.ahead = ahead);
        let files = files_of(&(0..names[0].1).map(|n| file(&format!("f{n}"), 'M', true, false)).collect::<Vec<_>>());
        let chosen = [("branch", "\"main\"".to_owned()), ("changes", files), ("ahead", ahead.to_string())];
        let panel = panel_of("row", ones, light, &chosen.each_ref().map(|(key, value)| (*key, value.as_str())));
        panel.for_all().into_iter().map(|all| all.says).collect::<Vec<_>>()
    };
    assert_eq!(says(&[("web", 3), ("server", 1)], 0), ["Commit 4 Files in web and server"]);
    assert_eq!(says(&[("web", 3), ("server", 1), ("docs", 0)], 2), ["Commit 4 Files in web and server", "Push in 3 Repositories"]);
    assert_eq!(says(&[("web", 3), ("server", 0)], 0), Vec::<String>::new());
    // One that Git waits in is left out: it would stop the others.
    let (ones, mut light) = many(&[("web", 1), ("server", 1)]);
    light.briefs[1].1.paused = Operation::named("merge");
    assert!(panel_of("row", ones, light, &[("changes", &files_of(&[file("a", 'M', true, false)]))]).for_all().is_empty());
}

#[test]
fn the_closed_panels_button_says_the_sum_of_the_headings() {
    let files = three();
    let mut panel = panel("beside", &web(&files));
    assert!(matches!(panel.pill(), Some(Pill::Lines(42, 7))));
    let more = Brief { files: 1, lines: (9, 2), complete: true, ..Brief::default() };
    panel.several[0].ones[1].brief = Some(more.clone());
    assert!(matches!(panel.pill(), Some(Pill::Lines(51, 9))));
    // Where the lines of one are not all counted, it says the files.
    panel.several[0].ones[1].brief = Some(Brief { complete: false, ..more });
    assert!(matches!(panel.pill(), Some(Pill::Files(4))));
}

#[test]
fn the_diff_page_goes_from_one_with_changes_to_the_next() {
    let (ones, light) = many(&[("web", 0), ("server", 1), ("docs", 2)]);
    let panel = panel_of("row", ones, light, &[("branch", "\"main\""), ("changes", &files_of(&[file("a", 'M', false, true)]))]);
    let beside: Vec<_> = panel.beside().into_iter().map(|one| (one.name, one.files)).collect();
    assert_eq!(beside, [("server".into(), Some(1)), ("docs".into(), Some(2)), ("web".into(), Some(0))]);
    // Of one alone there is nothing beside it.
    assert!(Shipping { works: vec![whole(WEB, WEB, &[])], front: true, ..Shipping::default() }.beside().is_empty());
}

/// Every shape of the example, long names and Turkish ones, one alone with
/// changes and twelve, wide and narrow, in every look and size.
#[test]
fn every_heading_has_room_for_its_name_and_nothing_stands_over_another() {
    let files = three();
    let mut panels = vec![("beside", panel("beside", &web(&files))), ("inside a folder", panel("inside a folder", &[("branch", "\"ms/fix\"")])), ("inside a repository", panel("inside a repository", &[]))];
    let named = |names: &[(&str, usize)], ahead: usize| {
        let (ones, mut light) = many(names);
        for (at, (_, brief)) in light.briefs.iter_mut().enumerate() {
            (brief.ahead, brief.conflicts) = (ahead, if at == 1 { 12 } else { 0 });
            brief.branch = if at % 2 == 0 { "main".into() } else { "özellik/uzun-bir-dal-adı-ki-sığmaz".into() };
            brief.pull = Some(PullMark { number: 12_345, state: "open".into(), checks: "failing".into(), ..PullMark::default() });
        }
        panel_of("row", ones, light, &[("branch", "\"main\"")])
    };
    panels.push(("long", named(&[("mağaza-yönetimi-ön-yüz-uygulaması", 128), ("İş-Akışı-Sunucusu-ve-Zamanlayıcı", 1), ("日本語のとても長いフォルダの名前", 40)], 21)));
    let twelve: Vec<String> = (0..12).map(|n| format!("servis-{n}")).collect();
    panels.push(("twelve", named(&twelve.iter().enumerate().map(|(at, name)| (name.as_str(), at % 3)).collect::<Vec<_>>(), 0)));
    for (name, panel) in &panels {
        for (width, scale, theme) in [240, 280, 304, 360, 520].into_iter().flat_map(|width| [(width, 1., &OLED), (width, 1.5, &DARK), (width, 2., &LIGHT), (width, 3., &DARK)]) {
            panel.several[0].room.replace(None);
            let look = look(width, scale);
            let (area, scene) = (look.area, panel.scene(&look, theme));
            let end = area.x + area.width;
            let headings = scene.words.lines().filter_map(|line| line.strip_prefix("ship-repository "));
            for heading in headings {
                let place: Vec<i32> = heading.split(' ').skip(1).take(4).map(|n| n.parse().unwrap()).collect();
                let whole = heading.splitn(6, ' ').nth(5).unwrap().split(", ").next().unwrap().split(" | ").next().unwrap();
                let within = |y: i32| y >= place[1] && y < place[1] + place[3];
                // Every text of the row, from left to right, as wide as it is
                // drawn.
                let mut texts: Vec<(i32, i32, String)> = Vec::new();
                for mark in &scene.marks {
                    if let Mark::Label { text, style, x, y, width: room, align, .. } = mark
                        && within(y - (4. * scale) as i32)
                    {
                        let wide = (style.wide(text) * scale).ceil() as i32;
                        assert!(*align == Align::Center || wide <= i32::from(*room) + 2, "{name} at {width}, {scale}: {text:?} needs {wide} in {room}");
                        texts.push((*x, x + wide.min(i32::from(*room)), text.to_string()));
                    }
                }
                texts.sort_by_key(|text| text.0);
                for pair in texts.windows(2) {
                    assert!(pair[0].1 <= pair[1].0 + 1, "{name} at {width}, {scale}: {:?} runs into {:?}", pair[0].2, pair[1].2);
                }
                assert!(texts.iter().all(|text| text.0 >= area.x && text.1 <= end + 1), "{name} at {width}, {scale}: {texts:?}");
                // Its name is there, whole or without its middle or its end.
                let first = texts.iter().find(|text| whole.starts_with(text.2.split('…').next().unwrap())).unwrap_or_else(|| panic!("{name} at {width}, {scale}: no {whole:?} among {texts:?}"));
                assert!(first.2.split('…').next().unwrap().chars().count() >= 3, "{name} at {width}, {scale}: {first:?}");
            }
        }
    }
}

#[test]
fn what_was_typed_for_one_is_its_own() {
    let files = three();
    let mut panel = panel("beside", &web(&files));
    panel.works[0].form = Some(Form::open(None));
    panel.works[0].form.as_mut().unwrap().text.insert("Half a thought");
    read_whole(&mut panel, SERVER, &[("changes", &files_of(&[file("a", 'M', true, false)]))]);
    let typed = |panel: &Shipping| panel.work().unwrap().form.as_ref().map(|form| form.text.field.value.clone()).unwrap_or_default();
    panel.turn_to(SERVER, Instant::now());
    assert_eq!(typed(&panel), "");
    panel.turn_to(WEB, Instant::now());
    assert_eq!(typed(&panel), "Half a thought");
}

/// A step for several that is at the first of these.
fn round(push: bool, left: &[(&str, &str)], turn: Turn) -> Round {
    let left = left.iter().map(|(id, name)| ((*id).to_owned(), (*name).to_owned())).collect();
    Round { push, left, went: Vec::new(), passed: Vec::new(), message: String::new(), writer: None, from: None, turn }
}

/// What one says at its end is where it went, which it passed by and why, and
/// where it did not go. Of one whose answer was lost nobody knows.
#[test]
fn a_step_for_several_says_at_its_end_what_was_done_and_what_was_not() {
    let says = |push: bool, went: &[&str], passed: &[(&str, &str)], left: &[(&str, &str)], why: Option<&str>, lost: bool| {
        let mut round = round(push, left, Turn::Runs);
        round.went = went.iter().map(|name| (*name).to_owned()).collect();
        round.passed = passed.iter().map(|(name, why)| ((String::new(), (*name).to_owned()), (*why).to_owned())).collect();
        round.says(why, lost)
    };
    let (server, docs) = (("2", "server"), ("3", "docs"));
    assert_eq!(says(false, &["web", "server"], &[], &[], None, false), "Committed in web and server.");
    assert_eq!(says(true, &["web", "server", "docs"], &[], &[], None, false), "Pushed 3 repositories.");
    assert_eq!(says(false, &["web"], &[], &[server], None, false), "Committed in web. server was not committed.");
    assert_eq!(says(true, &["web"], &[], &[server, docs], None, false), "Pushed web. server and docs were not pushed.");
    assert_eq!(says(false, &[], &[], &[server, docs], Some("server waits for your Allow"), false), "server and docs were not committed: server waits for your Allow.");
    let gone = "nothing is staged there any more";
    assert_eq!(says(false, &["web", "docs"], &[("server", gone)], &[], None, false), "Committed in web and docs. server was not committed: nothing is staged there any more.");
    assert_eq!(says(false, &[], &[("web", gone)], &[server], None, false), "web was not committed: nothing is staged there any more. server was not committed.");
    // What stands in red at it says of the lost one that it is to be looked at.
    assert_eq!(says(false, &["web"], &[], &[server, docs], None, true), "Committed in web. docs was not committed.");
    assert_eq!(says(false, &[], &[], &[server], None, true), "");
}

/// Other steps end as well where a commit of several is at it, as a tick that
/// was pressed meanwhile: the end of its own alone says how that went.
#[test]
fn a_step_for_several_goes_by_the_end_of_its_own_step() {
    let files = three();
    let mut work = whole("row", WEB, &web(&files));
    let mut ends = |of_the_round: bool, what: Doing, done: Done| {
        let (tx, answer) = mpsc::channel();
        work.job = Some(Job { what: Some(what), answer, round: of_the_round });
        tx.send(done).unwrap_or_else(|_| panic!("nobody listens"));
        assert!(work.poll(Instant::now()));
        work.ended
    };
    assert_eq!(ends(false, Doing::Stage, Done::Staged(None)), None);
    assert_eq!(ends(true, Doing::Commit, Done::Made(None)), Some(Ended::Went));
    // The tick that waited for the commit ends before anybody asked.
    assert_eq!(ends(false, Doing::Stage, Done::Staged(None)), Some(Ended::Went));
    assert_eq!(ends(false, Doing::Paging, Done::Failed("Refresh and try again.".into())), Some(Ended::Went));
    assert_eq!(ends(true, Doing::Commit, Done::Refused("The hook refused it.".into(), "no tabs in here".into())), Some(Ended::Stopped));
    assert_eq!(ends(true, Doing::Commit, Done::Failed("The commit could not be signed.".into())), Some(Ended::Stopped));
    for lost in [LOST, crate::projects::CHECK] {
        assert_eq!(ends(true, Doing::Push, Done::Failed(lost.into())), Some(Ended::Unknown));
    }
}

/// The words in the field, and those that wait under them, the last on top.
fn words_of(work: &Work) -> (String, Vec<&str>) {
    let field = work.form.as_ref().map(|form| form.text.field.value.clone()).unwrap_or_default();
    (field, work.own.iter().map(|own| own.field.value.as_str()).collect())
}

fn typed(work: &mut Work, words: &str) {
    let form = work.form.as_mut().unwrap();
    form.text = Editor::commit(words.into());
    form.edited();
}

/// The message of a commit in several takes the field of each, whatever was
/// typed there for that one alone. This is there again once the other went,
/// and one given before is not: a message that was corrected is so in all.
#[test]
fn a_message_for_several_goes_over_what_was_typed_for_one_alone() {
    let files = three();
    let open = |own: &str| {
        let mut work = whole("row", WEB, &web(&files));
        work.form = Some(Form::open(None));
        if !own.is_empty() {
            typed(&mut work, own);
        }
        work
    };
    let goes = |work: &mut Work| {
        let (tx, answer) = mpsc::channel();
        work.job = Some(Job { what: Some(Doing::Commit), answer, round: true });
        tx.send(Done::Made(work.state.clone().map(Box::new))).unwrap_or_else(|_| panic!("nobody listens"));
        assert!(work.poll(Instant::now()));
    };
    for own in ["Of its own", ""] {
        let under = Vec::from_iter(Some(own).filter(|own| !own.is_empty()));
        let mut work = open(own);
        work.give_words("In both");
        assert_eq!(words_of(&work), ("In both".into(), under.clone()));
        // A tick meanwhile closes the field and opens it anew.
        work.put_away();
        work.settle();
        assert_eq!(words_of(&work), ("In both".into(), under.clone()));
        work.give_words("In both #12");
        assert_eq!(words_of(&work), ("In both #12".into(), under));
        goes(&mut work);
        assert_eq!(words_of(&work), (own.into(), vec![]));
    }
    // One corrected here is this one's, and goes with its commit.
    let mut work = open("Of its own");
    work.give_words("In both");
    typed(&mut work, "In this one");
    work.give_words("In both again");
    assert_eq!(words_of(&work), ("In both again".into(), vec!["Of its own", "In this one"]));
    goes(&mut work);
    assert_eq!(words_of(&work), ("In this one".into(), vec!["Of its own"]));
    goes(&mut work);
    assert_eq!(words_of(&work), ("Of its own".into(), vec![]));
    // An amend keeps the field: it waits under that.
    let mut work = open("Of its own");
    work.draft = work.form.take().and_then(Form::draft);
    work.form = Some(Form::amending("0123456789".into()));
    typed(&mut work, "Of the last one");
    work.give_words("In both");
    assert_eq!(words_of(&work), ("Of the last one".into(), vec!["Of its own"]));
    work.form = None;
    work.settle();
    assert_eq!(words_of(&work), ("In both".into(), vec!["Of its own"]));
}

/// With none in sight the agent writes for each, also over words of its own.
/// Those are there again where it did not, and after what it wrote has gone.
#[test]
fn an_agent_writes_for_several_beside_what_was_typed_for_one_alone() {
    let files = three();
    let (ones, light) = many(&[("web", 3), ("server", 1)]);
    let mut panel = panel_of("row", ones, light, &web(&files));
    let (connection, id) = (panel.works[0].connection.clone(), panel.works[0].id.clone());
    for wrote in [true, false] {
        panel.works[0].form = Some(Form::open(None));
        typed(&mut panel.works[0], "Of its own");
        panel.works[0].give_words("");
        panel.works[0].commit_written = true;
        // The field stays empty for it, also as it is opened anew.
        panel.works[0].put_away();
        panel.works[0].settle();
        assert_eq!(words_of(&panel.works[0]), (String::new(), vec!["Of its own"]));
        panel.written(&connection, &id, if wrote { Ok("Draw twice\n".into()) } else { Err("Stopped. Nothing was written.".into()) });
        let work = &mut panel.works[0];
        assert_eq!(std::mem::take(&mut work.commit_go), wrote);
        if wrote {
            assert_eq!(words_of(work), ("Draw twice\n".into(), vec!["Of its own"]));
            // It is of the step for several as well.
            work.give_words("In both");
            work.own_again();
        }
        assert_eq!(words_of(work), ("Of its own".into(), vec![]));
    }
}

/// At the end the message is where it can go on, in sight, and in no other
/// field: that of the one that stopped it, or of the next to commit in.
#[test]
fn a_message_for_several_that_did_not_go_is_in_one_field() {
    let files = three();
    let ids = [0, 1, 2].map(|at| format!("{at:032x}"));
    let [web_id, server_id, docs_id] = &ids;
    // What was typed in which, what the step came to, and what is there then.
    let fields = |from: &str, went: &[&str], passed: &[&str], left: &[&str], turn: Turn, holds: Option<&str>| {
        let (ones, light) = many(&[("web", 3), ("server", 1), ("docs", 1)]);
        let mut panel = panel_of("row", ones, light, &web(&files));
        for id in [server_id, docs_id] {
            read_whole(&mut panel, id, &web(&files));
        }
        let begun = matches!(turn, Turn::Writes | Turn::Runs);
        let left: Vec<(&str, &str)> = left.iter().map(|id| (*id, "")).collect();
        let mut round = round(false, &left, turn);
        round.message = "In all".into();
        round.from = Some(from.to_owned()).filter(|from| !went.contains(&from.as_str()));
        round.went = went.iter().map(|_| String::new()).collect();
        round.passed = passed.iter().map(|id| (((*id).to_owned(), String::new()), String::new())).collect();
        for work in &mut panel.works {
            work.form = Some(Form::open(None));
            typed(work, "Its own");
            if work.id == from {
                typed(work, "In all");
            } else if begun && holds == Some(&work.id) {
                work.give_words("In all");
            }
            if went.contains(&work.id.as_str()) {
                work.form = Some(Form::open(None));
            }
        }
        round.leaves(panel.works.iter_mut(), holds);
        ids.each_ref().map(|id| words_of(panel.work_of(id).unwrap()).0)
    };
    let (web, server, docs) = (web_id.as_str(), server_id.as_str(), docs_id.as_str());
    // Typed in the first, which went or refused it.
    assert_eq!(fields(web, &[web], &[], &[server], Turn::Runs, Some(server)), ["", "In all", "Its own"]);
    assert_eq!(fields(web, &[], &[], &[web, server], Turn::Runs, Some(web)), ["In all", "Its own", "Its own"]);
    // Typed in the second, and the first refused it or could not begin.
    for turn in [Turn::Runs, Turn::Begins] {
        assert_eq!(fields(server, &[], &[], &[web, server], turn, Some(web)), ["In all", "", "Its own"]);
    }
    // One that is passed by has it where it is the next to commit in.
    assert_eq!(fields(web, &[web], &[server], &[], Turn::Begins, Some(server)), ["", "In all", "Its own"]);
    assert_eq!(fields(web, &[web], &[server], &[], Turn::Begins, None), ["", "Its own", "Its own"]);
    assert_eq!(fields(web, &[server], &[web], &[], Turn::Begins, None), ["In all", "", "Its own"]);
    // Typed in one the step was not for: it went from there too.
    assert_eq!(fields(docs, &[web, server], &[], &[], Turn::Begins, None), ["", "", ""]);
    assert_eq!(fields(docs, &[], &[web, server], &[], Turn::Begins, None), ["Its own", "Its own", "In all"]);
}

/// A commit that waited for its words goes once they are there, in whichever
/// repository or workspace it was pressed, and after a tick that is on its
/// way. That of a step for several is left to that.
#[test]
fn a_commit_goes_where_its_words_are_wherever_its_person_is() {
    let files = three();
    let (ones, light) = many(&[("web", 3), ("server", 1)]);
    let mut panel = panel_of("row", ones, light, &web(&files));
    let [web_id, server_id] = [0, 1].map(|at| format!("{at:032x}"));
    read_whole(&mut panel, &server_id, &web(&files));
    let mut elsewhere = whole("another", "another", &web(&files));
    elsewhere.connection = panel.works[0].connection.clone();
    panel.works.push(elsewhere);
    assert_eq!((panel.due(), panel.busy()), (None, false));
    for at in 0..3 {
        // It counts as on its way from the press on: no update restarts
        // Moonship then.
        panel.works[at].commit_written = true;
        assert_eq!((panel.due(), panel.busy()), (None, true));
        (panel.works[at].commit_written, panel.works[at].commit_go) = (false, true);
        assert_eq!((panel.due(), panel.busy()), (Some(at), true));
        let (_tick, answer) = mpsc::channel();
        panel.works[at].job = Some(Job { what: Some(Doing::Stage), answer, round: false });
        assert_eq!(panel.due(), None);
        panel.works[at].job = None;
        assert_eq!(panel.due(), Some(at));
        panel.works[at].commit_go = false;
    }
    let writer = Writer { profile: "claude".into(), title: "Claude Code".into() };
    let mut at_it = round(false, &[(&server_id, "server"), (&web_id, "web")], Turn::Writes);
    at_it.writer = Some(writer.clone());
    panel.several[0].round = Some(at_it);
    panel.works[1].commit_written = true;
    // Who writes is known also in front of another computer.
    let (_, id, by) = panel.wants_words().unwrap();
    assert_eq!((id, by), (server_id.clone(), Some(writer)));
    (panel.works[1].commit_written, panel.works[1].commit_go) = (false, true);
    assert_eq!(panel.due(), None);
}
