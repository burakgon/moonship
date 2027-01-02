//! What a window may be told, odd and damaged: by its Core, by another
//! computer, by the list it kept itself. None of it may end the App, which
//! would end again at each start.

use super::tests::glyphs;
use super::*;
use crate::app::dice::{Dice, plays, reached};
use crate::app::naming::Named;
use crate::app::projects::told;
use crate::app::theme::DARK;
use crate::chat::js::J;
use crate::layout::{Layout, Side};
use crate::rows::{Mark as Placed, Place as Of, Put, Row, Why, Wrote};
use std::cell::RefCell;

thread_local!(static GLYPHS: RefCell<Option<Glyphs>> = const { RefCell::new(None) });

const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Up, Side::Down];

fn row(dice: &mut Dice) -> Row {
    if dice.one_in(3) { Row::Workspace(workspace(dice)) } else { Row::Terminal(dice.id()) }
}

fn workspace(dice: &mut Dice) -> String {
    if dice.one_in(20) { dice.word() } else { format!("{:032x}", 1 + dice.below(8)) }
}

/// A time near now, a long time ago, or none there is.
fn time(dice: &mut Dice, now: u64) -> u64 {
    match dice.below(6) {
        0 => dice.number(),
        1 => now + dice.below(400_000) as u64,
        _ => now.saturating_sub(dice.below(1_000_000) as u64),
    }
}

/// A Sidebar as a Core may write it.
fn sidebar(dice: &mut Dice) -> Sidebar {
    let mut layout = Layout::default();
    for id in 1..=1 + dice.below(12) as u32 {
        match dice.below(4) {
            0 if id > 1 => layout.add_helper(id, 1 + dice.below(id as usize - 1) as u32),
            _ => layout.add(id),
        }
    }
    for _ in 0..dice.below(8) {
        let (id, other, side) = (dice.id(), dice.id(), *dice.pick(&SIDES));
        let _ = match dice.below(6) {
            0..=2 => layout.join(id, other, side),
            3 => layout.divide(id, side, dice.number() as u32),
            4 => layout.pin(id, true),
            _ => layout.focus(id),
        };
    }
    let now = crate::core::seconds();
    let mut told = layout.sidebar();
    let named = |dice: &mut Dice, most: usize| (0..dice.below(most)).map(|_| (dice.id(), dice.word())).collect::<Vec<_>>();
    told.unseen = (0..dice.below(5)).map(|_| dice.id()).collect();
    told.inbox_revision = dice.number();
    told.projects_revision = dice.number();
    told.chats = named(dice, 4);
    told.talks = named(dice, 6);
    told.helper_chats = named(dice, 4);
    told.profiles = named(dice, 4);
    told.clock = time(dice, now);
    told.since = (0..dice.below(10)).map(|_| (dice.id(), time(dice, now))).collect();
    told.asleep = (0..dice.below(4)).map(|_| (dice.id(), time(dice, now))).collect();
    told.workspaces = (0..dice.below(14)).map(|_| (dice.id(), workspace(dice))).collect();
    let mark = |dice: &mut Dice| Placed { put: [Put::Done, Put::Archived, Put::Snoozed(time(dice, now))][dice.below(3)], at: time(dice, now), why: *dice.pick(&Why::ALL) };
    told.list.marks = (0..dice.below(5)).map(|_| (row(dice), mark(dice))).collect();
    told.list.muted = dice.words(3);
    told.list.touched = (0..dice.below(5)).map(|_| (row(dice), time(dice, now))).collect();
    told.notices = (dice.number(), dice.number() as u32);
    told.updates = if dice.one_in(3) { dice.words(4).join("\t") } else { String::new() };
    told.tells_wrote = !dice.one_in(4);
    told.wrote = (0..dice.below(8))
        .map(|_| {
            let kind = *dice.pick(&[Of::Workspace, Of::Terminal, Of::Project]);
            let key = match kind {
                Of::Workspace => workspace(dice),
                Of::Terminal => dice.id().to_string(),
                Of::Project => dice.word(),
            };
            Wrote { kind, key, wrote: time(dice, now), looked: time(dice, now) }
        })
        .collect();
    told.said = dice.one_in(2).then(|| {
        (0..dice.below(6)).map(|_| format!("{} {} {}", dice.pick(&["kept", "unread", "branch", "named", "quiet"]), dice.id(), dice.word())).collect()
    });
    told
}

fn facts(dice: &mut Dice) -> Facts {
    Facts {
        id: dice.id(),
        title: dice.word(),
        program: dice.word(),
        exited: dice.one_in(6).then(|| dice.number() as i32),
        status: dice.pick(&["idle", "working", "blocked", "done", "error", "", "later"]).to_string(),
        kind: dice.pick(&["permission", "question", "auth", "", "later"]).to_string(),
        app: if dice.one_in(2) { "claude".into() } else { dice.word() },
        message: dice.word(),
        marks: dice.number(),
        inferred: dice.one_in(4),
        folder: dice.word(),
        name: if dice.one_in(3) { dice.word() } else { String::new() },
        conversation: dice.one_in(2),
        questions: if dice.one_in(3) { dice.number() as u32 } else { 0 },
        question_revision: dice.number(),
        asks_for: dice.word(),
        elsewhere: dice.one_in(3),
        sleep: dice.below(7) as u32,
        sleep_says: dice.word(),
    }
}

/// The same bytes with some of them another, gone or said twice.
fn damage(dice: &mut Dice, bytes: &mut Vec<u8>) {
    for _ in 0..1 + dice.below(4) {
        let at = dice.below(bytes.len());
        match dice.below(5) {
            0 => bytes.truncate(at),
            1 if at + 4 <= bytes.len() => bytes[at..at + 4].copy_from_slice(&(dice.number() as u32).to_le_bytes()),
            2 => drop(bytes.splice(at..at, [dice.next() as u8])),
            _ if !bytes.is_empty() => bytes[at] = dice.next() as u8,
            _ => {}
        }
    }
}

/// An answer as the window hears it from the wire, whole or damaged.
fn hears(dice: &mut Dice, bar: &Bar, answer: Reply) {
    let mut bytes = answer.encode();
    // The length is the wire's, and what stands behind it the answer's.
    bytes.drain(..4);
    if dice.one_in(4) {
        damage(dice, &mut bytes);
    }
    let mut told = lock(&bar.told);
    match Reply::decode(&bytes) {
        Some(Reply::Sidebar(sidebar)) => {
            reached("sidebars", 1);
            reached("rows told", sidebar.rows.len());
            let sidebar = told.put_right(*sidebar, crate::core::seconds());
            told.hears(sidebar);
        }
        Some(Reply::Facts(facts)) => {
            reached("facts", 1);
            drop(told.facts.insert(facts.id, facts));
        }
        _ => return reached("answers refused", 1),
    }
    told.changed = true;
}

/// A value of a list of projects where another is expected, or one of the
/// kind that is.
fn value(dice: &mut Dice, deep: usize) -> J {
    match dice.below(if deep > 3 { 5 } else { 8 }) {
        0 => J::Null,
        1 => J::Bool(dice.one_in(2)),
        2 => J::Num(dice.number() as f64),
        3 | 4 => J::Str(dice.word()),
        5 | 6 => J::Arr((0..dice.below(4)).map(|_| value(dice, deep + 1)).collect()),
        _ => J::Obj((0..dice.below(4)).map(|_| (dice.word(), value(dice, deep + 1))).collect()),
    }
}

/// Puts another value somewhere into `of`, takes one out or has one twice.
pub(super) fn bends(dice: &mut Dice, of: &mut J) {
    let here = dice.one_in(4);
    match of {
        J::Obj(members) if !members.is_empty() => {
            let at = dice.below(members.len());
            match dice.below(12) {
                0 => drop(members.remove(at)),
                1 => {
                    let again = members[at].clone();
                    members.push(again);
                }
                2 => members[at].1 = value(dice, 0),
                _ => bends(dice, &mut members[at].1),
            }
        }
        J::Arr(all) if !all.is_empty() => {
            let at = dice.below(all.len());
            match dice.below(12) {
                0 => drop(all.remove(at)),
                1 => {
                    let again = all[at].clone();
                    all.insert(at, again);
                }
                2 => all.push(value(dice, 0)),
                _ => bends(dice, &mut all[at]),
            }
        }
        J::Str(text) if !here => *text = dice.word(),
        J::Num(n) if !here => *n = dice.number() as f64,
        J::Bool(on) if !here => *on = !*on,
        other => *other = value(dice, 1),
    }
}

/// The answer to `projects list`, as a computer may write it.
fn projects(dice: &mut Dice) -> String {
    if dice.one_in(3) {
        let name = *dice.pick(&["beside", "inside a folder", "inside a repository", "one", "an earlier version"]);
        let mut told = J::parse(told::list(name)).unwrap();
        for _ in 0..dice.below(6) {
            bends(dice, &mut told);
        }
        return told.text();
    }
    const ROOTS: &[&str] = &["/code/orbit", "/code/atlas", "/", "", "/code/orbit/", "/a/orbit", "/b/orbit", "/code/日本", "/code/İş", "orbit", "~", "/code/orbit/web", "//", "/code/👩\u{200d}👩\u{200d}👧"];
    let mut free: Vec<u32> = (1..=12).collect();
    let mut taken = |dice: &mut Dice, most: usize| -> J {
        let count = dice.below(most).min(free.len());
        J::Arr((0..count).map(|_| J::Num(f64::from(free.remove(dice.below(free.len()))))).collect())
    };
    let on = |dice: &mut Dice| J::Bool(dice.one_in(2));
    let mut all = Vec::new();
    for n in 1..=dice.below(9) {
        let root = *dice.pick(ROOTS);
        let folder = if dice.one_in(2) { root.to_owned() } else { format!("/code/.trees/{}", dice.word()) };
        let mut ws = J::obj().with("id", format!("{n:032x}")).with("project", if dice.one_in(2) { "orbit".to_owned() } else { dice.word() }).with("root", root).with("name", dice.word()).with("folder", folder);
        ws = ws.with("branch", if dice.one_in(3) { String::new() } else { dice.word() }).with("terminals", taken(dice, 4));
        for key in ["git", "deletable", "named", "pinned", "archived", "missing"] {
            if dice.one_in(3) {
                ws = ws.with(key, on(dice));
            }
        }
        for key in ["color", "mark", "issue", "stage", "place", "abreast", "formerly", "words", "setup", "repositories", "actions", "pull", "added", "port", "making"] {
            if dice.one_in(5) {
                ws = ws.with(key, value(dice, 0));
            }
        }
        if dice.one_in(3) {
            ws = ws.with("mark", dice.word()).with("color", *dice.pick(&["red", "blue", "teal", "none"]));
        }
        if dice.one_in(3) {
            let repositories = (0..dice.below(5)).map(|k| J::obj().with("id", format!("{k:032x}")).with("name", dice.word()).with("at", dice.word()).with("folder", dice.word()).with("source", dice.word()).with("branch", dice.word())).collect();
            ws = ws.with("repositories", J::Arr(repositories));
        }
        all.push(ws);
    }
    let temps = (0..dice.below(4)).map(|n| J::obj().with("id", format!("temp-{n}")).with("project", "").with("root", *dice.pick(ROOTS)).with("name", dice.word()).with("folder", *dice.pick(ROOTS)).with("branch", "").with("terminals", taken(dice, 3)).with("keepIn", workspace(dice)).with("checkout", dice.word())).collect();
    let mut told = J::obj().with("version", 1.).with("workspaces", J::Arr(all)).with("temps", J::Arr(temps)).with("agents", J::Arr(vec!["claude".into(), "codex".into()]));
    for key in ["sharedWorkspaces", "workspaceTasks", "setups", "agentModels", "uploads", "conversations", "agentVersions", "agentUpdates", "actions", "pullRequests", "ports", "projectRepositories", "tempProjects", "repositoriesUnread", "startKeys"] {
        told = told.with(key, on(dice));
    }
    let profiles = (0..dice.below(5)).map(|n| J::obj().with("id", format!("p{n}")).with("agent", *dice.pick(&["claude", "codex", "pi", "agy", "later"])).with("title", dice.word()).with("name", dice.word()).with("colour", dice.word()).with("signIn", dice.word()).with("fallback", format!("p{}", dice.below(5)))).collect();
    told = told.with("profiles", J::Arr(profiles));
    for key in ["lastStart", "arriving", "groups", "abreast", "making", "moonship", "agentSetup", "network"] {
        if dice.one_in(3) {
            told = told.with(key, value(dice, 0));
        }
    }
    if dice.one_in(3) {
        bends(dice, &mut told);
    }
    told.text()
}

/// A kept list, a line of it damaged now and then.
fn kept(dice: &mut Dice) -> Vec<Group> {
    let mut text = String::from("moonship list 1\n");
    let field = |dice: &mut Dice| dice.word().replace(['\t', '\n', '\r'], " ");
    let times = |dice: &mut Dice| format!("{} {}", dice.number(), dice.number());
    for n in 0..1 + dice.below(3) {
        text += &format!("computer\tfar{n}\t{}\t{}\t10\nprojects\t{}\n", dice.number(), field(dice), field(dice));
        for _ in 0..dice.below(5) {
            let root = if dice.one_in(2) { "/code/orbit".into() } else { field(dice) };
            let words: Vec<String> = (0..5).map(|_| field(dice)).collect();
            let digits: String = (0..7).map(|_| char::from(b'0' + dice.below(2) as u8)).collect();
            let maybe = |dice: &mut Dice| if dice.one_in(3) { String::new() } else { dice.id().to_string() };
            text += &format!("row\t{}\t{root}\torbit\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t", workspace(dice), words[0], words[1], words[2], words[3], words[4], dice.number(), dice.below(9), maybe(dice), maybe(dice));
            text += &format!("{}\t{}\t{}\t{digits}\t{}\t{}\n", times(dice), times(dice), if dice.one_in(3) { String::new() } else { format!("done {} person", dice.number()) }, dice.number(), field(dice));
            for _ in 0..dice.below(3) {
                text += &format!("{}{}\t{}\t{}\t{}\t{}\t{}\t{}\t1111\n", dice.pick(&["agent\t", "helper\t1\t", "helper\t\t"]), dice.id(), dice.pick(&["claude", "codex", "", "x"]), field(dice), dice.below(9), maybe(dice), times(dice), "");
            }
        }
    }
    let mut bytes = text.into_bytes();
    if dice.one_in(4) {
        damage(dice, &mut bytes);
    }
    super::list::kept::groups_of(&String::from_utf8_lossy(&bytes))
}

/// Everything a window asks of its list as it draws, and as somebody moves
/// over it and presses.
fn looks(dice: &mut Dice, bar: &mut Bar) {
    const SIZES: &[(usize, usize)] = &[(0, 0), (1, 1), (300, 120), (700, 300), (1280, 800), (2560, 1600), (5000, 60), (90, 3000)];
    let scale = *dice.pick(&[1., 1.25, 1.5, 2.]);
    let size = *dice.pick(SIZES);
    bar.lay_out(size, scale);
    GLYPHS.with_borrow_mut(|glyphs_of| {
        let glyphs = glyphs_of.get_or_insert_with(|| glyphs(1.));
        bar.measure(glyphs);
    });
    reached("marks", bar.marks(&DARK).len());
    drop(bar.over(&DARK));
    reached("plain windows", usize::from(bar.describe().contains("start-plain ")));
    reached("rows drawn", bar.describe().lines().filter(|line| ["workspace ", "agent ", "helper ", "heading ", "temp ", "tab "].iter().any(|kind| line.starts_with(kind))).count());
    for _ in 0..1 + dice.below(8) {
        let at = (dice.below(size.0 + 40) as f64 - 20., dice.below(size.1 + 40) as f64 - 20.);
        let id = dice.id();
        match dice.below(18) {
            0 => bar.look_at(id),
            1 => {
                bar.point_at(Some(at));
                drop(bar.tip());
            }
            2 => {
                bar.start_drag(id, at, dice.one_in(2));
                bar.drag_to((at.0 + dice.below(900) as f64, at.1));
                drop(bar.end_drag());
            }
            3 => drop(bar.nudge(*dice.pick(&SIDES))),
            4 => drop(bar.pane_in(*dice.pick(&SIDES))),
            5 => drop(bar.resume(&workspace(dice))),
            6 => drop(bar.open_page(700 + dice.below(3) as u32, id, Opening::Tab)),
            7 => drop((bar.heading_at(at.0, at.1), bar.list_action_at(at.0, at.1), bar.button_at(at.0, at.1))),
            8 => {
                let what = [Named::Tab(id), Named::Row(id), Named::Workspace(workspace(dice))];
                reached("names placed", usize::from(bar.name_place(dice.pick(&what)).is_some()));
            }
            9 => drop((bar.name(id), bar.terminal_title(id), bar.untitled(id), bar.kind(id))),
            10 => drop((bar.tab_order(), bar.attention(), bar.ids(), bar.row_in_front(), bar.archived(), bar.snoozed())),
            11 => drop(bar.scroll_list(dice.below(4000) as f64 - 2000., true)),
            12 => drop(bar.pick_at(at.0, at.1, dice.one_in(2))),
            13 => bar.spin(dice.next() as u8),
            14 => {
                let mut seeing = bar.seeing();
                seeing.filter = *dice.pick(&super::tidy::Filter::ALL);
                (seeing.hide_done, seeing.hide_empty) = (dice.one_in(2), dice.one_in(2));
                bar.see(seeing);
            }
            15 => drop((bar.chat_line(id), bar.helpers_of(id), bar.split_of(id), bar.profile_of(id).is_some())),
            16 => drop(bar.row_action(dice.below(12))),
            _ => {
                bar.hide(dice.one_in(2));
                bar.set_width(dice.below(900) as f64);
            }
        }
    }
    bar.lay_out(size, scale);
    drop(bar.marks(&DARK));
    drop(bar.describe());
}

#[test]
fn nothing_its_core_or_a_computer_tells_ends_the_window() {
    plays("the list", &["sidebars", "facts", "lists taken", "rows drawn", "names placed", "plain windows"], |dice| {
        let mut bar = Bar::new(Shared::default());
        // One that ended twice as it opened is told the same things as any other.
        (bar.plain, bar.bare, bar.anew) = (dice.one_in(3), dice.one_in(2), dice.one_in(2));
        for _ in 0..1 + dice.below(5) {
            match dice.below(4) {
                0 => {
                    let told = sidebar(dice);
                    hears(dice, &bar, Reply::Sidebar(Box::new(told)));
                }
                1 => {
                    for _ in 0..dice.below(12) {
                        let told = facts(dice);
                        hears(dice, &bar, Reply::Facts(told));
                    }
                }
                2 => {
                    let taken = bar.projects.takes(&projects(dice));
                    reached(if taken { "lists taken" } else { "lists refused" }, 1);
                    if taken {
                        bar.number_matching_panes();
                        bar.look_again();
                    }
                }
                _ => {
                    let mut groups = vec![Group::local()];
                    groups.extend(kept(dice));
                    if dice.one_in(2) {
                        let mut far = Bar::new(Shared::default());
                        far.projects.takes(&projects(dice));
                        let told = sidebar(dice);
                        hears(dice, &far, Reply::Sidebar(Box::new(told)));
                        far.take();
                        groups.push(far.group("workbench", dice.pick(&["online", "retrying", "offline", "connecting"]), &dice.word()));
                    }
                    bar.groups_changed("local", groups);
                }
            }
            bar.take();
            looks(dice, &mut bar);
        }
    });
}
