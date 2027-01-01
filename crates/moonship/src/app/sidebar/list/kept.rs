//! What each other computer told last of its projects, kept on this one: a
//! window has all of them in their places from its start, and those of a
//! computer that does not answer stay. Of one that the person disconnected
//! the list has nothing any more, but new work can still begin in a project of
//! it, which leads to its connection. The names of their rows are in it, when
//! the person wrote there and of which repository each project is, no word
//! that was said; and nobody but they can read the file.
use super::*;
use crate::app::kept::{self, ASKED_AGAIN, MOST};
use std::cell::OnceCell;
use std::cmp::Reverse;
use std::time::Instant;

/// The first line of the file: a version that writes another reads nothing
/// here, and begins anew.
const FIRST: &str = "moonship list 1";
/// How often it is written anew though nothing but the time is another, so
/// that it says how old it is.
const AGAIN: u64 = 600;

/// What one computer told last.
struct Told {
    group: Group,
    /// The person disconnected it since: it is in no list, for new work alone.
    let_go: bool,
    /// Its projects as new work has them, in one line; and read back, once
    /// they are asked for.
    projects: String,
    list: OnceCell<Option<Box<Bar>>>,
}

/// The lists of the other computers as they were told last, by their names.
#[derive(Default)]
pub struct Kept {
    all: Vec<Told>,
    /// What the file has, without when each was told, and when it was written.
    text: String,
    at: u64,
    path: Option<std::path::PathBuf>,
    /// When what was told before could not be read last: until it can be, it
    /// is not written over.
    unread: Option<Instant>,
}

impl Kept {
    /// What the window before this one was told. The tests never read the
    /// person's own.
    pub fn load() -> Kept {
        let mut kept = Kept { path: kept::place("list-kept"), ..Kept::default() };
        kept.take_up();
        kept
    }

    /// Takes in what the file has of computers that told nothing since.
    fn take_up(&mut self) {
        let Some(path) = &self.path else { return };
        let held = match kept::read(path) {
            Ok(held) => held.unwrap_or_default(),
            // One that is too large stays so. All that is in it is told again.
            Err(_) if std::fs::metadata(path).is_ok_and(|meta| meta.len() > MOST) => Vec::new(),
            Err(why) => {
                if self.unread.is_none() {
                    eprintln!("moonship: cannot read {}: {why}", path.display());
                }
                self.unread = Some(Instant::now());
                return;
            }
        };
        self.unread = None;
        let before = read(&String::from_utf8_lossy(&held));
        self.all.extend(before.into_iter().filter(|told| !self.all.iter().any(|now| now.group.name == told.group.name)).collect::<Vec<_>>());
    }

    /// The computers the list has something of.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.all.iter().filter(|told| !told.let_go).map(|told| told.group.name.as_str())
    }

    /// What a computer told last, where it told anything and the person did
    /// not disconnect it.
    pub fn group(&self, name: &str, status: &str, detail: &str) -> Option<Group> {
        let told = self.all.iter().find(|told| told.group.name == name && !told.let_go)?;
        Some(Group { status: status.to_owned(), detail: detail.to_owned(), ..told.group.clone() })
    }

    /// The projects of a computer as it told them last, with when the person
    /// wrote in each: for new work, also where they disconnected it.
    pub fn list(&self, name: &str) -> Option<&Bar> {
        let told = self.all.iter().find(|told| told.group.name == name)?;
        told.list.get_or_init(|| told.read_back().map(Box::new)).as_deref()
    }

    /// Takes in what the list has of each computer now: of one that answers
    /// what it tells, with its `projects` for new work. One that the person
    /// disconnected leaves the list, and all of it goes once it is no computer
    /// of theirs. This computer needs none of it.
    pub fn hear(&mut self, groups: &[Group], projects: impl Fn(&str) -> Option<String>) {
        let now = crate::core::seconds();
        if self.unread.is_some_and(|tried| tried.elapsed() >= ASKED_AGAIN) {
            self.take_up();
        }
        let here = |name: &str| groups.iter().find(|group| group.name == name);
        self.all.retain(|told| here(&told.group.name).is_some_and(|group| group.status != "removed"));
        for told in &mut self.all {
            // Until it tells its projects anew.
            told.let_go |= here(&told.group.name).is_some_and(Group::left);
        }
        for group in groups.iter().filter(|group| group.name != "local" && group.connected() && group.told) {
            let new = Told { group: group.bare_bones(now), let_go: false, projects: projects(&group.name).unwrap_or_default(), list: OnceCell::new() };
            match self.all.iter_mut().find(|told| told.group.name == group.name) {
                Some(told) => *told = new,
                None => self.all.push(new),
            }
        }
        let text = write(&self.all, false);
        if self.unread.is_some() || text == self.text && now.saturating_sub(self.at) < AGAIN {
            return;
        }
        if let Some(path) = &self.path {
            kept::later(path, write(&self.all, true).into_bytes(), None);
        }
        (self.text, self.at) = (text, now);
    }
}

impl Told {
    fn read_back(&self) -> Option<Bar> {
        let mut bar = Bar::new(Shared::default());
        (bar.away, bar.projects) = (true, projects::Projects::kept(&self.projects)?);
        let wrote = |entry: &Entry| crate::rows::Wrote { kind: Of::Project, key: entry.root.clone(), wrote: entry.whole.wrote, looked: entry.whole.looked };
        bar.sidebar.wrote = self.group.rows.iter().filter(|entry| entry.own && !entry.temp).map(wrote).collect();
        bar.sidebar.tells_wrote = true;
        Some(bar)
    }
}

impl Group {
    /// Whether the person let go of it: its projects leave the list at once.
    /// One that cannot be reached until they do something about it keeps them.
    pub(super) fn left(&self) -> bool {
        matches!(self.status.as_str(), "offline" | "removed")
    }

    /// What it told last, until it tells anew: it does not answer yet, though
    /// the way to it may be there.
    pub fn until_told(mut self) -> Group {
        if self.connected() {
            (self.status, self.detail) = ("connecting".into(), "Connecting…".into());
        }
        self
    }

    /// What of it is kept: neither what goes on nor what anyone said, and no
    /// start that this window waits for.
    fn bare_bones(&self, now: u64) -> Group {
        let mut group = self.clone();
        group.rows.retain(|entry| entry.start.is_none() && entry.coming.is_none());
        (group.heard, group.told, group.status, group.detail, group.unread) = (now, false, "retrying".into(), String::new(), None);
        group.tell(0);
        group
    }
}

/// A line of the file: its fields, with a tab before each but the first.
#[derive(Default)]
struct Line(String);

impl Line {
    fn new(what: &str) -> Line {
        Line(what.to_owned())
    }

    fn text(mut self, text: &str) -> Line {
        self.0.push('\t');
        self.0.extend(text.chars().map(|letter| if letter.is_control() { ' ' } else { letter }));
        self
    }

    fn number(self, number: impl std::fmt::Display) -> Line {
        self.text(&number.to_string())
    }

    fn maybe(self, number: Option<impl std::fmt::Display>) -> Line {
        self.text(&number.map(|number| number.to_string()).unwrap_or_default())
    }

    fn flags(self, flags: &[bool]) -> Line {
        self.text(&flags.iter().map(|&flag| if flag { '1' } else { '0' }).collect::<String>())
    }

    fn times(self, times: Times) -> Line {
        self.number(times.wrote).number(times.looked)
    }

    fn put(self, put: Option<Placed>) -> Line {
        let words = put.map(|mark| {
            let until = if let Put::Snoozed(until) = mark.put { until } else { 0 };
            format!("{} {until} {} {}", mark.put.word(), mark.at, mark.why.word())
        });
        self.text(&words.unwrap_or_default())
    }

    fn end(self, out: &mut String) {
        out.push_str(&self.0);
        out.push('\n');
    }
}

/// The fields of a line, in their order.
struct Fields<'a>(std::str::Split<'a, char>);

impl Fields<'_> {
    fn text(&mut self) -> Option<String> {
        self.0.next().map(str::to_owned)
    }

    fn number<T: std::str::FromStr>(&mut self) -> Option<T> {
        self.0.next()?.parse().ok()
    }

    /// One that may be none; a field that is no number is no line of ours.
    fn maybe<T: std::str::FromStr>(&mut self) -> Option<Option<T>> {
        let field = self.0.next()?;
        if field.is_empty() { Some(None) } else { field.parse().ok().map(Some) }
    }

    fn flags<const N: usize>(&mut self) -> Option<[bool; N]> {
        let flags: Vec<bool> = self.0.next()?.chars().map(|flag| flag == '1').collect();
        flags.try_into().ok()
    }

    fn times(&mut self) -> Option<Times> {
        Some(Times { wrote: self.number()?, looked: self.number()? })
    }

    fn put(&mut self) -> Option<Option<Placed>> {
        let field = self.0.next()?;
        if field.is_empty() {
            return Some(None);
        }
        let mut words = field.split(' ');
        let (put, until, at, why) = (words.next()?, words.next()?.parse().ok()?, words.next()?.parse().ok()?, words.next()?);
        let put = match put {
            "done" => Put::Done,
            "snoozed" => Put::Snoozed(until),
            "archived" => Put::Archived,
            _ => return None,
        };
        Some(Some(Placed { put, at, why: crate::rows::Why::named(why)? }))
    }
}

/// All of them, or where that is more than is read again, those that told
/// something last: each whole.
fn write(all: &[Told], dated: bool) -> String {
    let each: Vec<String> = all.iter().map(|told| lines(told, dated)).collect();
    let mut newest: Vec<usize> = (0..all.len()).collect();
    newest.sort_by_key(|&at| Reverse(all[at].group.heard));
    let (mut room, mut fits) = (MOST as usize - FIRST.len() - 1, vec![false; all.len()]);
    for at in newest {
        fits[at] = each[at].len() <= room;
        room -= if fits[at] { each[at].len() } else { 0 };
    }
    let fitting = each.iter().zip(fits).filter(|(_, fits)| *fits).map(|(lines, _)| lines.as_str());
    [FIRST, "\n"].into_iter().chain(fitting).collect()
}

fn lines(Told { group, let_go, projects, .. }: &Told, dated: bool) -> String {
    let mut out = String::new();
    Line::new("computer").text(&group.name).number(if dated { group.heard } else { 0 }).text(&group.keeper).flags(&[group.bare, *let_go]).end(&mut out);
    Line::new("projects").text(projects).end(&mut out);
    for entry in &group.rows {
        let line = Line::new("row").text(&entry.workspace).text(&entry.root).text(&entry.project).text(&entry.name).text(&entry.aside).text(&entry.folder).text(&entry.issue).text(&entry.letters);
        let line = line.number(entry.hue).number(entry.shared).maybe(entry.terminal).maybe(entry.last).times(entry.times).times(entry.whole).put(entry.put);
        line.flags(&[entry.own, entry.temp, entry.apart, entry.archived, entry.pinned, entry.lifted, entry.muted]).number(entry.shells).text(&entry.on).end(&mut out);
        let mut told = |line: Line, agent: &Agent| {
            let line = line.number(agent.terminal).text(&agent.who).text(&agent.name).number(agent.shared).maybe(agent.hue).times(agent.times).put(agent.put);
            // The first was whether its mark is told (0.50.0): it always is.
            line.flags(&[true, agent.rings, agent.muted, agent.pinned]).end(&mut out);
        };
        entry.agents.iter().for_each(|agent| told(Line::new("agent"), agent));
        // Told since 0.56: an older version passes over them.
        entry.helpers.iter().for_each(|helper| told(Line::new("helper").maybe(helper.under), helper));
    }
    out
}

/// How far two names go alike, in one that was read: never into the middle of
/// a letter.
fn alike_in(name: &str, shared: usize) -> usize {
    (0..=shared.min(name.len())).rev().find(|&at| name.is_char_boundary(at)).unwrap_or(0)
}

/// Reads what was written: a line that is not whole is passed over, with what
/// would be under it.
fn read(text: &str) -> Vec<Told> {
    let mut lines = text.lines();
    if lines.next() != Some(FIRST) {
        return vec![];
    }
    let mut all: Vec<Told> = Vec::new();
    // Whether what comes next has its line.
    let (mut computer, mut row) = (false, false);
    for line in lines {
        let mut fields = Fields(line.split('\t'));
        match fields.text().as_deref() {
            Some("computer") => {
                let read = computer_from(&mut fields);
                (computer, row) = (read.is_some(), false);
                all.extend(read);
            }
            Some("projects") if computer => {
                all.last_mut().zip(fields.text()).into_iter().for_each(|(told, projects)| told.projects = projects);
            }
            Some("row") if computer => {
                let read = entry_from(&mut fields);
                row = read.is_some();
                all.last_mut().map(|told| &mut told.group.rows).into_iter().for_each(|rows| rows.extend(read.clone()));
            }
            Some(what @ ("agent" | "helper")) if row => {
                let Some(entry) = all.last_mut().and_then(|told| told.group.rows.last_mut()) else { continue };
                match what {
                    "agent" => entry.agents.extend(agent_from(&mut fields)),
                    _ => entry.helpers.extend(fields.maybe().and_then(|under| Some(Helper { under, agent: agent_from(&mut fields)? }))),
                }
            }
            _ => {}
        }
    }
    all
}

fn computer_from(fields: &mut Fields<'_>) -> Option<Told> {
    let (name, heard, keeper, [bare, let_go]) = (fields.text()?, fields.number()?, fields.text()?, fields.flags()?);
    let group = Group { name, keeper, heard, bare, status: "retrying".into(), detail: String::new(), ..Group::local() };
    Some(Told { group, let_go, projects: String::new(), list: OnceCell::new() })
}

fn entry_from(fields: &mut Fields<'_>) -> Option<Entry> {
    let mut text = || fields.text();
    let (workspace, root, project, name, aside, folder, issue, letters) = (text()?, text()?, text()?, text()?, text()?, text()?, text()?, text()?);
    let (hue, shared): (usize, usize) = (fields.number()?, fields.number()?);
    let (terminal, last) = (fields.maybe()?, fields.maybe()?);
    let (times, whole, put) = (fields.times()?, fields.times()?, fields.put()?);
    let [own, temp, apart, archived, pinned, lifted, muted] = fields.flags()?;
    // Told since 0.50.2.
    let shells = fields.number().unwrap_or(0);
    // Not told before its row said it.
    let on = fields.text().unwrap_or_default();
    Some(Entry {
        workspace,
        root,
        project,
        terminal,
        letters,
        hue: hue % HUES,
        shared: alike_in(&name, shared),
        name,
        aside,
        folder,
        apart,
        on,
        issue,
        line: String::new(),
        told: false,
        age: String::new(),
        state: State::Quiet,
        inferred: false,
        times,
        ago: String::new(),
        whole,
        shells,
        last,
        paged: false,
        own,
        archived,
        pinned,
        lifted,
        agents: vec![],
        helpers: vec![],
        waiting: 0,
        start: None,
        begins: None,
        coming: None,
        put,
        muted,
        touched: Some(times.looked).filter(|&looked| looked > 0),
        elsewhere: None,
        project_windowed: false,
        temp,
    })
}

fn agent_from(fields: &mut Fields<'_>) -> Option<Agent> {
    let (terminal, who, name) = (fields.number()?, fields.text()?, fields.text()?);
    let shared: usize = fields.number()?;
    let hue: Option<usize> = fields.maybe()?;
    let (times, put) = (fields.times()?, fields.put()?);
    let [_, rings, muted, pinned] = fields.flags()?;
    Some(Agent {
        terminal,
        icon: Icon::agent(&who),
        who,
        hue: hue.map(|hue| hue % HUES),
        rings,
        shared: alike_in(&name, shared),
        name,
        line: String::new(),
        told: false,
        age: String::new(),
        times,
        ago: String::new(),
        state: State::Quiet,
        inferred: false,
        put,
        touched: Some(times.looked).filter(|&looked| looked > 0),
        muted,
        pinned,
        stands: Default::default(),
        cut: false,
        chats: false,
    })
}

/// The computers of a kept list, for a test that damages it.
#[cfg(all(test, target_os = "linux"))]
pub(in crate::app::sidebar) fn groups_of(text: &str) -> Vec<Group> {
    read(text).into_iter().map(|told| told.group).collect()
}

#[cfg(test)]
impl Kept {
    /// What is kept where a computer once told one project, with an agent in
    /// it: for the tests of whoever puts the list together.
    pub fn of_one(computer: &str) -> Kept {
        let mut bar = super::tests::listing(&[("notes", "", "notes", "main", &[4])]);
        super::tests::agent(&mut bar, 4, "idle", "");
        let mut kept = Kept::default();
        kept.hear(&[bar.group(computer, "online", "Online")], |_| Some(bar.projects.to_keep()));
        kept
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent, helps, listing, wrote};
    use super::*;

    /// A computer with as many projects as it may have, in folders with long
    /// names.
    fn large() -> Bar {
        let (mut bar, prefix) = (listing(&[]), "/long-parent".repeat(30));
        for at in 0..1024 {
            let name = format!("repo-{at}");
            let mut row = listing(&[(&name, "", &name, "main", &[])]).projects.workspaces.pop().unwrap();
            (row.root, row.folder, row.added) = (format!("{prefix}/{name}"), format!("{prefix}/{name}"), at);
            bar.projects.workspaces.push(row);
        }
        bar.projects.index();
        bar
    }

    /// More than is read again is not written: of many such computers those
    /// that answered last are there at the next start. None was before.
    #[test]
    fn of_more_than_is_read_again_those_stay_that_told_something_last() {
        let (bar, folder) = (large(), std::env::temp_dir().join(format!("ms-lists-{}", std::process::id())));
        kept::TESTS.with(|own| *own.borrow_mut() = Some(folder.clone()));
        let projects = bar.projects.to_keep();
        let groups: Vec<_> = (0..8).map(|at| bar.group(&format!("desk-{at}"), "online", "Online")).collect();
        let mut all = Kept::load();
        all.hear(&groups, |_| Some(projects.clone()));
        all.all.iter_mut().for_each(|told| told.group.heard += if told.group.name == "desk-6" { 60 } else { 0 });
        all.text.clear();
        // Those that answer no more stay as long as there is room for them.
        let gone: Vec<_> = groups.iter().cloned().map(|group| Group { status: "retrying".into(), told: false, ..group }).collect();
        all.hear(&gone, |_| None);
        kept::settle();
        let held = std::fs::read(kept::place("list-kept").unwrap()).unwrap();
        let next = Kept::load();
        assert!(held.len() as u64 <= MOST && next.names().count() > 1, "{} bytes, {:?}", held.len(), next.names().collect::<Vec<_>>());
        assert!(next.names().any(|name| name == "desk-6") && next.list("desk-6").is_some_and(|bar| bar.projects.mains().count() == 1024));
        kept::TESTS.with(|own| *own.borrow_mut() = None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_was_told_before_is_not_written_over_as_long_as_it_cannot_be_read() {
        let folder = std::env::temp_dir().join(format!("ms-lists-unread-{}", std::process::id()));
        kept::TESTS.with(|own| *own.borrow_mut() = Some(folder.clone()));
        let (path, away) = (kept::place("list-kept").unwrap(), folder.join("away"));
        let (told, projects) = workbench();
        let other = Group { name: "attic".into(), ..told.clone() };
        let mut before = Kept::load();
        before.hear(&[told.clone(), other.clone()], |_| Some(projects.clone()));
        kept::settle();
        std::fs::rename(&path, &away).unwrap();
        std::fs::create_dir(&path).unwrap();
        // One of them answers, the other one not yet.
        let silent = Group { status: "connecting".into(), rows: vec![], told: false, ..other };
        let mut next = Kept::load();
        next.hear(&[told.clone(), silent.clone()], |_| Some(projects.clone()));
        kept::settle();
        assert!(path.is_dir() && next.names().eq(["workbench"]));
        std::fs::remove_dir(&path).unwrap();
        std::fs::rename(&away, &path).unwrap();
        next.unread = next.unread.map(|tried| tried - ASKED_AGAIN);
        next.hear(&[told, silent], |_| Some(projects.clone()));
        kept::settle();
        assert!(next.names().eq(["workbench", "attic"]) && Kept::load().names().count() == 2);
        kept::TESTS.with(|own| *own.borrow_mut() = None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A computer with a project that has a piece of work with two agents,
    /// one of which asks and one has a Helper, a row put away, and one that is
    /// on its way.
    fn workbench() -> (Group, String) {
        let mut bar = listing(&[("notes", "", "notes", "main", &[1]), ("notes", "/w/sync", "Sync across ağ", "ms/sync", &[2, 3]), ("orbit", "", "orbit", "main", &[4])]);
        agent(&mut bar, 1, "idle", "Finished the list");
        agent(&mut bar, 2, "blocked", "May I delete secret.txt?");
        agent(&mut bar, 3, "working", "Reading");
        agent(&mut bar, 4, "idle", "");
        helps(&mut bar, &[(5, 3)]);
        agent(&mut bar, 5, "working", "Counting");
        wrote(&mut bar, &[(1, 600), (2, 60), (3, 7200), (4, 90_000), (5, 7200)]);
        let done = Placed { put: Put::Snoozed(crate::core::seconds() + 3600), at: 100, why: crate::rows::Why::Person };
        bar.sidebar.list = crate::rows::Told { marks: vec![(Row::Terminal(1), done)], ..Default::default() };
        bar.sidebar.pinned = vec![3];
        let coming = Arriving { id: "c1".into(), folder: "/code/hello".into(), title: "hello".into(), ..Default::default() };
        bar.projects.offers.arriving.push(coming);
        bar.projects.index();
        (bar.group("workbench", "online", "Online"), bar.projects.to_keep())
    }

    #[test]
    fn a_computer_more_costs_no_other_its_list_wherever_the_writing_of_them_ends() {
        let hears = |names: &[&str]| {
            let (told, projects) = workbench();
            let groups: Vec<_> = names.iter().map(|name| Group { name: (*name).into(), ..told.clone() }).collect();
            Kept::load().hear(&groups, |_| Some(projects.clone()));
            // What the disk did not take is tried once more.
            kept::settle();
            kept::settle();
        };
        let all = || {
            let kept = Kept::load();
            let mut names: Vec<String> = kept.names().filter(|name| kept.list(name).is_some()).map(str::to_owned).collect();
            names.sort_unstable();
            names
        };
        crate::alone::at_every_step(
            |dir| kept::as_in(&dir.join("state"), || hears(&["workbench"])),
            |_| hears(&["attic", "workbench"]),
            |_, how| {
                let now = all();
                assert!(now == ["attic", "workbench"] || how != "count" && now == ["workbench"], "{how}: {now:?}");
                hears(&["attic", "workbench"]);
                assert_eq!(all(), ["attic", "workbench"], "{how}");
            },
        );
    }

    #[test]
    fn what_a_computer_told_last_is_there_for_the_next_window_with_no_word_that_was_said() {
        let (told, projects) = workbench();
        let mut kept = Kept::default();
        kept.hear(&[Group::local(), told.clone()], |_| Some(projects.clone()));
        assert_eq!(kept.names().collect::<Vec<_>>(), ["workbench"]);
        let text = write(&kept.all, true);
        for said in ["Finished the list", "secret.txt", "Reading", "Counting", "hello"] {
            assert!(!text.contains(said), "{said}: {text}");
        }
        // Each row reads back as it was, and says how old it is.
        let all = read(&text);
        assert_eq!(write(&all, true), text);
        let read = &all[0].group;
        let agents = |entry: &Entry| entry.agents.iter().map(|agent| (agent.terminal, agent.times, agent.put, agent.pinned)).collect::<Vec<_>>();
        let helpers = |entry: &Entry| entry.helpers.iter().map(|helper| (helper.under, helper.terminal, helper.name.clone(), helper.times)).collect::<Vec<_>>();
        let rows = |group: &Group| group.rows.iter().map(|entry| (entry.name.clone(), entry.on.clone(), entry.times, entry.last, agents(entry), helpers(entry))).collect::<Vec<_>>();
        assert_eq!(rows(read), rows(&Group { rows: told.rows.iter().filter(|entry| entry.coming.is_none()).cloned().collect(), ..told.clone() }));
        assert_eq!(read.rows.iter().flat_map(helpers).map(|(under, id, ..)| (under, id)).collect::<Vec<_>>(), [(Some(3), 5)]);
        assert!(read.lost() && read.heard > 0 && read.rows.iter().all(|entry| !entry.state.signed() && entry.line.is_empty()));
        // While the way there is broken it stays as it is; it leaves the list
        // with the person's own word, and new work has it all the same.
        for (status, stays) in [("retrying", true), ("connecting", true), ("failed", true), ("offline", false)] {
            let mut kept = Kept { all: super::read(&text), ..Kept::default() };
            kept.hear(&[Group { status: status.into(), rows: vec![], told: false, ..told.clone() }], |_| None);
            assert_eq!(kept.group("workbench", "retrying", "").is_some(), stays, "{status}");
            assert_eq!(kept.names().count(), usize::from(stays), "{status}");
            assert_eq!(kept.list("workbench").unwrap().projects.mains().count(), 2, "{status}");
        }
        for groups in [vec![Group::local()], vec![Group::local(), Group { status: "removed".into(), rows: vec![], told: false, ..told.clone() }]] {
            let mut gone = Kept { all: super::read(&text), ..Kept::default() };
            gone.hear(&groups, |_| None);
            assert!(gone.names().count() == 0 && gone.list("workbench").is_none());
        }
    }

    /// Its projects wait for new work as they were told, also for the next
    /// window, each with when the person wrote there; and the list has them
    /// again only once it tells them itself.
    #[test]
    fn a_computer_that_was_disconnected_keeps_its_projects_for_new_work_alone() {
        let (told, projects) = workbench();
        let mut kept = Kept::default();
        kept.hear(std::slice::from_ref(&told), |_| Some(projects.clone()));
        let has = |kept: &Kept| {
            let bar = kept.list("workbench")?;
            let all = bar.projects.mains().map(|ws| (ws.project.clone(), bar.written_in(&ws.root) > 0)).collect::<Vec<_>>();
            Some((all, bar.projects.ready, bar.away))
        };
        let whole = Some((vec![("notes".to_owned(), true), ("orbit".to_owned(), true)], false, true));
        assert_eq!(has(&kept), whole);
        let now = |status: &str| Group { status: status.into(), rows: vec![], told: false, ..told.clone() };
        kept.hear(&[now("offline")], |_| None);
        let mut next = Kept { all: read(&write(&kept.all, true)), ..Kept::default() };
        for kept in [&kept, &next] {
            assert_eq!((has(kept), kept.names().count(), kept.group("workbench", "connecting", "").is_none()), (whole.clone(), 0, true));
        }
        next.hear(&[now("connecting")], |_| None);
        assert!(next.group("workbench", "connecting", "").is_none());
        next.hear(std::slice::from_ref(&told), |_| Some(projects.clone()));
        assert!(next.group("workbench", "retrying", "").is_some());
    }

    #[test]
    fn a_kept_list_that_is_cut_short_or_of_another_version_gives_only_what_is_whole() {
        let mut kept = Kept::default();
        let (told, projects) = workbench();
        kept.hear(&[told], |_| Some(projects.clone()));
        let text = write(&kept.all, true);
        let whole = read(&text);
        for at in (0..text.len()).filter(|&at| text.is_char_boundary(at)) {
            let cut = read(&text[..at]);
            assert!(cut.iter().flat_map(|told| &told.group.rows).count() <= whole[0].group.rows.len());
            // Of its projects there are all or none.
            assert!(cut.iter().filter_map(Told::read_back).all(|bar| bar.projects.mains().count() == 2));
        }
        assert!(read(&text.replacen(FIRST, "moonship list 2", 1)).is_empty());
        // A row whose line is broken takes its agents with it: they are not
        // the row's before it.
        let broken: String = text.lines().map(|line| if line.contains("Sync") { "row\tid\n".to_owned() } else { format!("{line}\n") }).collect();
        let rows: Vec<_> = read(&broken)[0].group.rows.iter().map(|entry| (entry.name.clone(), entry.agents.len())).collect();
        assert_eq!(rows, [("notes".to_owned(), 1), ("orbit".to_owned(), 1)]);
        // A name keeps to its line and its field, whatever is in it.
        assert_eq!(Line::new("row").text("one\ttwo\nthree").text("four").0, "row\tone two three\tfour");
        // Nothing is cut into the middle of a letter.
        assert_eq!([0, 1, 2, 3, 9].map(|shared| alike_in("ağ", shared)), [0, 1, 1, 3, 3]);
    }
}
