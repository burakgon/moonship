//! What each other computer told last of its projects, kept on this one: a
//! window has all of them in their places from its start, and those of a
//! computer that does not answer stay. The names of their rows are in it and
//! when the person wrote there, no word that was said; and nobody but they
//! can read the file.
use super::*;

/// The first line of the file: a version that writes another reads nothing
/// here, and begins anew.
const FIRST: &str = "moonship list 1";
/// More than this no list is.
const MOST: u64 = 8 << 20;
/// How often it is written anew though nothing but the time is another, so
/// that it says how old it is.
const AGAIN: u64 = 600;

/// The lists of the other computers as they were told last, by their names.
#[derive(Default)]
pub struct Kept {
    groups: Vec<Group>,
    /// What the file has, without when each was told, and when it was written.
    text: String,
    at: u64,
    path: Option<std::path::PathBuf>,
}

impl Kept {
    /// What the window before this one was told. The tests never read the
    /// person's own.
    pub fn load() -> Kept {
        let path = crate::restore::path().map(|path| path.with_file_name("list-kept")).filter(|_| !cfg!(test));
        let text = path.as_ref().and_then(|path| crate::notifications::read_limited(path, MOST)).unwrap_or_default();
        Kept { groups: read(&String::from_utf8_lossy(&text)), path, ..Kept::default() }
    }

    /// The computers it has something of.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.groups.iter().map(|group| group.name.as_str())
    }

    /// What a computer told last, where it told anything.
    pub fn group(&self, name: &str, status: &str, detail: &str) -> Option<Group> {
        let group = self.groups.iter().find(|group| group.name == name)?;
        Some(Group { status: status.to_owned(), detail: detail.to_owned(), ..group.clone() })
    }

    /// Takes in what the list has of each computer now: of one that answers
    /// what it tells, and nothing any more of one that the person disconnected
    /// or took off the list. This computer needs none of it.
    pub fn hear(&mut self, groups: &[Group]) {
        let now = crate::core::seconds();
        let here = |name: &str| groups.iter().find(|group| group.name == name);
        self.groups.retain(|kept| here(&kept.name).is_some_and(|group| !group.left()));
        for group in groups.iter().filter(|group| group.name != "local" && group.connected() && group.told) {
            let bare = group.bare_bones(now);
            match self.groups.iter_mut().find(|kept| kept.name == group.name) {
                Some(kept) => *kept = bare,
                None => self.groups.push(bare),
            }
        }
        let text = write(&self.groups, false);
        if text == self.text && now.saturating_sub(self.at) < AGAIN {
            return;
        }
        if let Some(path) = &self.path
            && let Err(reason) = crate::restore::write(path, write(&self.groups, true).as_bytes())
        {
            eprintln!("moonship: {}: {reason}", path.display());
        }
        (self.text, self.at) = (text, now);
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
        (group.heard, group.told, group.status, group.detail) = (now, false, "retrying".into(), String::new());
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

fn write(groups: &[Group], dated: bool) -> String {
    let mut out = format!("{FIRST}\n");
    for group in groups {
        Line::new("computer").text(&group.name).number(if dated { group.heard } else { 0 }).text(&group.keeper).flags(&[group.bare]).end(&mut out);
        for entry in &group.rows {
            let line = Line::new("row").text(&entry.workspace).text(&entry.root).text(&entry.project).text(&entry.name).text(&entry.aside).text(&entry.folder).text(&entry.issue).text(&entry.letters);
            let line = line.number(entry.hue).number(entry.shared).maybe(entry.terminal).maybe(entry.last).times(entry.times).times(entry.whole).put(entry.put);
            line.flags(&[entry.own, entry.temp, entry.apart, entry.archived, entry.pinned, entry.lifted, entry.muted]).end(&mut out);
            for agent in &entry.agents {
                let line = Line::new("agent").number(agent.terminal).text(&agent.who).text(&agent.name).number(agent.shared).maybe(agent.hue).times(agent.times).put(agent.put);
                line.flags(&[agent.unusual, agent.rings, agent.muted, agent.pinned]).end(&mut out);
            }
        }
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
fn read(text: &str) -> Vec<Group> {
    let mut lines = text.lines();
    if lines.next() != Some(FIRST) {
        return vec![];
    }
    let mut groups: Vec<Group> = Vec::new();
    // Whether what comes next has its line.
    let (mut computer, mut row) = (false, false);
    for line in lines {
        let mut fields = Fields(line.split('\t'));
        match fields.text().as_deref() {
            Some("computer") => {
                let read = computer_from(&mut fields);
                (computer, row) = (read.is_some(), false);
                groups.extend(read);
            }
            Some("row") if computer => {
                let read = entry_from(&mut fields);
                row = read.is_some();
                groups.last_mut().map(|group| &mut group.rows).into_iter().for_each(|rows| rows.extend(read.clone()));
            }
            Some("agent") if row => {
                let agents = groups.last_mut().and_then(|group| group.rows.last_mut()).map(|entry| &mut entry.agents);
                agents.into_iter().for_each(|agents| agents.extend(agent_from(&mut fields)));
            }
            _ => {}
        }
    }
    groups
}

fn computer_from(fields: &mut Fields<'_>) -> Option<Group> {
    let (name, heard, keeper, [bare]) = (fields.text()?, fields.number()?, fields.text()?, fields.flags()?);
    Some(Group { name, keeper, heard, bare, status: "retrying".into(), detail: String::new(), rows: vec![], told: false })
}

fn entry_from(fields: &mut Fields<'_>) -> Option<Entry> {
    let mut text = || fields.text();
    let (workspace, root, project, name, aside, folder, issue, letters) = (text()?, text()?, text()?, text()?, text()?, text()?, text()?, text()?);
    let (hue, shared): (usize, usize) = (fields.number()?, fields.number()?);
    let (terminal, last) = (fields.maybe()?, fields.maybe()?);
    let (times, whole, put) = (fields.times()?, fields.times()?, fields.put()?);
    let [own, temp, apart, archived, pinned, lifted, muted] = fields.flags()?;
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
        issue,
        line: String::new(),
        told: false,
        age: String::new(),
        state: State::Quiet,
        inferred: false,
        times,
        ago: String::new(),
        whole,
        whole_ago: String::new(),
        last,
        own,
        archived,
        pinned,
        lifted,
        agents: vec![],
        helpers: vec![],
        waiting: 0,
        start: None,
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
    let [unusual, rings, muted, pinned] = fields.flags()?;
    Some(Agent {
        terminal,
        icon: Icon::agent(&who),
        who,
        unusual,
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
    })
}

#[cfg(test)]
impl Kept {
    /// What is kept where a computer once told one project, with an agent in
    /// it: for the tests of whoever puts the list together.
    pub fn of_one(computer: &str) -> Kept {
        let mut bar = super::tests::listing(&[("notes", "", "notes", "main", &[4])]);
        super::tests::agent(&mut bar, 4, "idle", "");
        let mut kept = Kept::default();
        kept.hear(&[bar.group(computer, "online", "Online")]);
        kept
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent, listing, wrote};
    use super::*;

    /// A computer with a project that has a piece of work with two agents,
    /// one of which asks, a row put away, and one that is on its way.
    fn workbench() -> Group {
        let mut bar = listing(&[("notes", "", "notes", "main", &[1]), ("notes", "/w/sync", "Sync across ağ", "ms/sync", &[2, 3]), ("orbit", "", "orbit", "main", &[4])]);
        agent(&mut bar, 1, "idle", "Finished the list");
        agent(&mut bar, 2, "blocked", "May I delete secret.txt?");
        agent(&mut bar, 3, "working", "Reading");
        agent(&mut bar, 4, "idle", "");
        wrote(&mut bar, &[(1, 600), (2, 60), (3, 7200), (4, 90_000)]);
        let done = Placed { put: Put::Snoozed(crate::core::seconds() + 3600), at: 100, why: crate::rows::Why::Person };
        bar.sidebar.list = crate::rows::Told { marks: vec![(Row::Terminal(1), done)], ..Default::default() };
        bar.sidebar.pinned = vec![3];
        let coming = Arriving { id: "c1".into(), folder: "/code/hello".into(), title: "hello".into(), ..Default::default() };
        bar.projects.offers.arriving.push(coming);
        bar.projects.index();
        bar.group("workbench", "online", "Online")
    }

    #[test]
    fn what_a_computer_told_last_is_there_for_the_next_window_with_no_word_that_was_said() {
        let told = workbench();
        let mut kept = Kept::default();
        kept.hear(&[Group::local(), told.clone()]);
        assert_eq!(kept.names().collect::<Vec<_>>(), ["workbench"]);
        let text = write(&kept.groups, true);
        for said in ["Finished the list", "secret.txt", "Reading", "hello"] {
            assert!(!text.contains(said), "{said}: {text}");
        }
        // Each row reads back as it was, and says how old it is.
        let read = read(&text);
        assert_eq!(write(&read, true), text);
        let rows = |group: &Group| group.rows.iter().map(|entry| (entry.name.clone(), entry.times, entry.last, entry.agents.iter().map(|agent| (agent.terminal, agent.times, agent.put, agent.pinned)).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!(rows(&read[0]), rows(&Group { rows: told.rows.iter().filter(|entry| entry.coming.is_none()).cloned().collect(), ..told.clone() }));
        assert!(read[0].lost() && read[0].heard > 0 && read[0].rows.iter().all(|entry| !entry.state.signed() && entry.line.is_empty()));
        // While the way there is broken it stays as it is; it leaves with the
        // person's own word.
        for (status, stays) in [("retrying", true), ("connecting", true), ("failed", true), ("offline", false)] {
            let mut kept = Kept { groups: read.clone(), ..Kept::default() };
            kept.hear(&[Group { status: status.into(), rows: vec![], told: false, ..told.clone() }]);
            assert_eq!(kept.group("workbench", "retrying", "").is_some(), stays, "{status}");
        }
        let mut gone = Kept { groups: read, ..Kept::default() };
        gone.hear(&[Group::local()]);
        assert_eq!(gone.names().count(), 0);
    }

    #[test]
    fn a_kept_list_that_is_cut_short_or_of_another_version_gives_only_what_is_whole() {
        let mut kept = Kept::default();
        kept.hear(&[workbench()]);
        let text = write(&kept.groups, true);
        let whole = read(&text);
        for at in (0..text.len()).filter(|&at| text.is_char_boundary(at)) {
            let cut = read(&text[..at]);
            assert!(cut.iter().flat_map(|group| &group.rows).count() <= whole[0].rows.len());
        }
        assert!(read(&text.replacen(FIRST, "moonship list 2", 1)).is_empty());
        // A row whose line is broken takes its agents with it: they are not
        // the row's before it.
        let broken: String = text.lines().map(|line| if line.contains("Sync") { "row\tid\n".to_owned() } else { format!("{line}\n") }).collect();
        let rows: Vec<_> = read(&broken)[0].rows.iter().map(|entry| (entry.name.clone(), entry.agents.len())).collect();
        assert_eq!(rows, [("notes".to_owned(), 1), ("orbit".to_owned(), 1)]);
        // A name keeps to its line and its field, whatever is in it.
        assert_eq!(Line::new("row").text("one\ttwo\nthree").text("four").0, "row\tone two three\tfour");
        // Nothing is cut into the middle of a letter.
        assert_eq!([0, 1, 2, 3, 9].map(|shared| alike_in("ağ", shared)), [0, 1, 1, 3, 3]);
    }
}
