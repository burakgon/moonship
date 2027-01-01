//! In which order the list stands, and which of its drawers are open: by
//! when the person last wrote. It knows no computer and draws nothing:
//! `docs/cases/order.txt` says what it does, and the iPhone and Android do
//! the same.
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Untouched for so long, drawers may shut and open by themselves.
const PAUSE: u64 = 3600;
/// For so long after the person last wrote there a drawer stands open, and
/// a row is no older one.
pub const FRESH: u64 = 12 * 3600;
/// An older row alone stands where it is: a line for it would save nothing.
const FEWEST: usize = 2;

/// A project as its computer tells it now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    /// Its computer and its folder: one name for good.
    pub key: String,
    pub pinned: bool,
    /// When the person last wrote in it at all, by this computer's clock: 0
    /// where they never did, or nobody knows. What an agent or a scheduled
    /// task began in it is later than that.
    pub wrote: u64,
    /// The same of what is open there and has no row: the shells in its own
    /// folder.
    pub shells: u64,
    /// How far the same time can come out another way at the next start, as
    /// the clocks of two computers are measured anew.
    pub leeway: u64,
    pub rows: Vec<Line>,
}

impl Told {
    /// By what it stands: by the last they wrote in what is there. What was
    /// closed, or put away, holds it up no more, as nothing one sees there
    /// would say why; nor does what they did not begin and never wrote in.
    /// Where nothing else is left, or nobody knows of any, it is by when they
    /// last wrote in it at all.
    fn stands(&self) -> u64 {
        let rows = self.rows.iter().map(|row| row.wrote).filter(|&wrote| self.theirs(wrote)).max().unwrap_or(0);
        if rows > 0 { rows.max(self.shells) } else { self.wrote }
    }

    /// Whether a row has its time by what the person did: a program that
    /// begins one leaves the project's where it was.
    fn theirs(&self, wrote: u64) -> bool {
        self.wrote == 0 || wrote <= self.wrote
    }
}

/// A piece of work or an agent in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub key: String,
    /// When they last wrote in it, or when it was begun, whoever did.
    pub wrote: u64,
    /// It works, asks, failed, or has an answer nobody read.
    pub alive: bool,
    pub front: bool,
    pub pinned: bool,
}

/// What the list shows of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub key: String,
    pub open: bool,
    /// Its rows from the top, also of a drawer that is shut.
    pub rows: Vec<String>,
    /// So many of them, at the end, are under one line.
    pub older: usize,
    /// By what it stands, and whether none of its rows says so: they gave a
    /// command to a shell since.
    pub wrote: u64,
    pub untold: bool,
}

/// What a hand did to a drawer last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Opened(u64),
    /// Shut, when they had last written there at this time.
    Shut(u64),
}

#[derive(Clone, Debug, Default)]
struct Drawer {
    open: bool,
    /// When they had last written there, as it was told last.
    wrote: u64,
    /// The rows it had then, and those of them that are under the line.
    known: HashSet<String>,
    older: HashSet<String>,
    /// Nothing is under the line until the drawers are looked at again.
    all: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Order {
    touched: Option<u64>,
    drawers: HashMap<String, Drawer>,
    hands: HashMap<String, Hand>,
}

fn since(time: u64, now: u64) -> bool {
    time > 0 && now.saturating_sub(time) < FRESH
}

impl Line {
    /// Whether it may go under the line of the older ones.
    fn older(&self, now: u64) -> bool {
        !self.alive && !self.front && !self.pinned && !since(self.wrote, now)
    }
}

/// Those of its rows that may go under the line, never all of them: the last
/// written stays, also under pinned ones.
fn older<'a>(now: u64, rows: &'a [&Line]) -> impl Iterator<Item = &'a Line> {
    let last = rows.iter().map(|row| row.wrote).max();
    let stays = rows.iter().position(|row| Some(row.wrote) == last);
    rows.iter().enumerate().filter(move |(at, row)| Some(*at) != stays && row.older(now)).map(|(_, row)| *row)
}

/// The last written on top. Where two were written in at once the one their
/// computer lists first stands first: the sort keeps the order of equals.
pub fn sorted(rows: &[Line]) -> Vec<&Line> {
    let mut rows: Vec<&Line> = rows.iter().collect();
    rows.sort_by_key(|row| (!row.pinned, Reverse(row.wrote)));
    rows
}

impl Order {
    /// What a hand did to its drawers before: kept with the window.
    pub fn with_hands(hands: impl IntoIterator<Item = (String, Hand)>) -> Self {
        Self { hands: hands.into_iter().collect(), ..Self::default() }
    }

    pub fn hands(&self) -> impl Iterator<Item = (&String, &Hand)> {
        self.hands.iter()
    }

    /// The same read only later: what a hand did since stays.
    pub fn had_hands(&mut self, before: impl IntoIterator<Item = (String, Hand)>) {
        for (key, hand) in before {
            self.hands.entry(key).or_insert(hand);
        }
    }

    /// The person uses the window: from now on no drawer shuts under their
    /// hands.
    pub fn touch(&mut self, now: u64) {
        self.touched = Some(now);
    }

    /// Whether drawers may shut and open by themselves.
    pub fn free(&self, now: u64) -> bool {
        self.touched.is_none_or(|at| now.saturating_sub(at) >= PAUSE)
    }

    pub fn open(&mut self, key: &str, now: u64) {
        self.hands.insert(key.to_owned(), Hand::Opened(now));
        if let Some(drawer) = self.drawers.get_mut(key) {
            // One that stood open keeps its line of older rows.
            drawer.all |= !drawer.open;
            drawer.open = true;
        }
    }

    pub fn shut(&mut self, key: &str) {
        if let Some(drawer) = self.drawers.get_mut(key) {
            drawer.open = false;
            self.hands.insert(key.to_owned(), Hand::Shut(drawer.wrote));
        }
    }

    /// The line of its older rows was pressed.
    pub fn more(&mut self, key: &str) {
        if let Some(drawer) = self.drawers.get_mut(key) {
            drawer.all = true;
        }
    }

    /// Takes in what the computers tell now, and says what the list shows.
    pub fn take(&mut self, now: u64, told: &[Told]) -> Vec<Shown> {
        let free = self.free(now);
        let mut before = std::mem::take(&mut self.drawers);
        let mut places: Vec<&Told> = told.iter().collect();
        // Pinned ones as their computer lists them.
        places.sort_by_key(|one| (!one.pinned, Reverse(if one.pinned { 0 } else { one.stands() })));
        let show = |one: &Told| {
            let rows = sorted(&one.rows);
            let drawer = match before.remove(&one.key).filter(|_| !free) {
                Some(drawer) => self.hold(now, one, &rows, drawer),
                None => self.begin(now, one, &rows),
            };
            let (rows, older) = drawer.shown(&rows);
            let wrote = one.stands();
            let untold = one.rows.iter().all(|row| row.wrote != wrote);
            let shown = Shown { key: one.key.clone(), open: drawer.open, rows, older, wrote, untold };
            self.drawers.insert(one.key.clone(), drawer);
            shown
        };
        places.into_iter().map(show).collect()
    }

    /// A drawer as it is at first, and again once nobody used the window for
    /// a while.
    fn begin(&mut self, now: u64, told: &Told, rows: &[&Line]) -> Drawer {
        let open = match self.hands.get(&told.key) {
            Some(Hand::Shut(at)) if told.wrote <= at.saturating_add(told.leeway) => false,
            Some(Hand::Opened(at)) if since(*at, now) => true,
            _ => {
                self.hands.remove(&told.key);
                since(told.stands(), now) || rows.iter().any(|row| row.alive || row.front)
            }
        };
        let older = older(now, rows).map(|row| row.key.clone()).collect();
        Drawer { open, wrote: told.wrote, known: rows.iter().map(|row| row.key.clone()).collect(), older, all: false }
    }

    /// The same while they use it: it neither shuts nor opens, and nothing
    /// goes under its line, but for what they write in and what is new.
    fn hold(&mut self, now: u64, told: &Told, rows: &[&Line], mut drawer: Drawer) -> Drawer {
        if told.wrote > drawer.wrote {
            drawer.wrote = told.wrote;
            // Long ago it is no news: a computer that did not tell it before
            // does so once it has a new version, or answers again.
            if !drawer.open && since(told.wrote, now) {
                self.hands.remove(&told.key);
                (drawer.open, drawer.all) = (true, false);
            }
        }
        drawer.older.extend(older(now, rows).filter(|row| !drawer.known.contains(&row.key)).map(|row| row.key.clone()));
        drawer.known = rows.iter().map(|row| row.key.clone()).collect();
        drawer.older.retain(|key| older(now, rows).any(|row| row.key == *key));
        drawer
    }
}

impl Drawer {
    /// Its rows, those under the line at the end, and how many those are.
    fn shown(&self, rows: &[&Line]) -> (Vec<String>, usize) {
        let key = |row: &&Line| row.key.clone();
        let (under, over): (Vec<&Line>, Vec<&Line>) = rows.iter().partition(|row| !self.all && self.older.contains(&row.key));
        if under.len() < FEWEST {
            return (rows.iter().map(key).collect(), 0);
        }
        (over.iter().chain(&under).map(key).collect(), under.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 1_000_000_000;

    fn ago(word: &str, now: u64) -> u64 {
        if word == "-" {
            return 0;
        }
        let (number, unit) = word.split_at(word.len() - 1);
        now - number.parse::<u64>().unwrap() * match unit { "m" => 60, "h" => 3600, "d" => 86400, _ => panic!("{word}") }
    }

    fn set(row: &mut Line, what: &str) {
        (row.alive, row.front, row.pinned) = (false, false, false);
        for word in what.split(',').filter(|word| *word != "-") {
            match word {
                "works" | "asks" | "failed" | "unread" => row.alive = true,
                "front" => row.front = true,
                "pin" => row.pinned = true,
                // Its project does not have its time: nobody wrote there.
                "begun" => {}
                _ => panic!("{word}"),
            }
        }
    }

    fn line(shown: &Shown) -> String {
        if !shown.open {
            return format!("{}=-", shown.key);
        }
        let mut words = shown.rows[..shown.rows.len() - shown.older].to_vec();
        if shown.older > 0 {
            words.push(format!("+{}", shown.older));
        }
        format!("{}={}", shown.key, words.join(","))
    }

    /// Goes through cases in the words of docs/cases/order.txt: how many there
    /// were, and how many lists they looked at.
    fn runs(file: &str) -> (usize, usize) {
        let (mut order, mut told, mut now, mut case, mut seen, mut cases) = (Order::default(), Vec::<Told>::new(), START, "", 0, 0);
        for (at, text) in file.lines().enumerate().filter(|(_, text)| !text.is_empty() && !text.starts_with('#')) {
            let words: Vec<&str> = text.split('\t').collect();
            let find = |told: &mut Vec<Told>, key: &str| told.iter().position(|one| one.key == key).unwrap_or_else(|| panic!("line {}: {key}", at + 1));
            // What stands before the first thing that happens is one telling.
            if !matches!(words[0], "case" | "project" | "row" | "shell" | "new") {
                order.take(now, &told);
            }
            match words[..] {
                ["case", name] => (order, told, now, case, cases) = (Order::default(), vec![], START, name, cases + 1),
                ["project", key, wrote, what] => told.push(Told { key: key.into(), wrote: ago(wrote, now), pinned: what == "pin", ..Told::default() }),
                ["row", project, key, wrote, what] => {
                    let mut row = Line { key: key.into(), wrote: ago(wrote, now), ..Line::default() };
                    set(&mut row, what);
                    let one = find(&mut told, project);
                    if !what.split(',').any(|word| word == "begun") {
                        told[one].wrote = told[one].wrote.max(row.wrote);
                    }
                    told[one].rows.push(row);
                }
                ["tells", project, key, wrote] => {
                    let one = find(&mut told, project);
                    let at = ago(wrote, now);
                    told[one].rows.iter_mut().find(|row| row.key == key).unwrap().wrote = at;
                    told[one].wrote = told[one].wrote.max(at);
                }
                ["shell", project, wrote] => {
                    let one = find(&mut told, project);
                    told[one].shells = ago(wrote, now);
                    told[one].wrote = told[one].wrote.max(told[one].shells);
                }
                ["new"] => {}
                ["wait", time] => now += now - ago(time, now),
                ["touch"] => order.touch(now),
                ["write", project, key] => {
                    let one = find(&mut told, project);
                    let row = told[one].rows.iter_mut().find(|row| row.key == key).unwrap();
                    // Two of one second are one after the other.
                    now += 1;
                    (row.wrote, told[one].wrote) = (now, now);
                }
                ["is", project, key, what] => {
                    let one = find(&mut told, project);
                    set(told[one].rows.iter_mut().find(|row| row.key == key).unwrap(), what);
                }
                ["gone", project] => told.retain(|one| one.key != project),
                ["gone", project, key] => {
                    let one = find(&mut told, project);
                    told[one].rows.retain(|row| row.key != key);
                }
                ["open", project] => order.open(project, now),
                ["shut", project] => order.shut(project),
                ["more", project] => order.more(project),
                ["go", project, key] => {
                    for one in &mut told {
                        for row in &mut one.rows {
                            row.front = one.key == project && row.key == key;
                        }
                    }
                    order.open(project, now);
                }
                ["pin", project] | ["unpin", project] => {
                    let one = find(&mut told, project);
                    told[one].pinned = words[0] == "pin";
                }
                ["list", ref want @ ..] => {
                    let have: Vec<String> = order.take(now, &told).iter().map(line).collect();
                    assert_eq!(have, want, "line {} of {case:?}", at + 1);
                    seen += 1;
                }
                _ => panic!("line {}: {text}", at + 1),
            }
        }
        (cases, seen)
    }

    #[test]
    fn the_list_stands_as_the_shared_cases_say() {
        let (cases, seen) = runs(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/cases/order.txt")));
        assert!(cases >= 25 && seen >= 35, "{cases} cases, {seen} lists");
    }

    /// Somebody who pins a row sees it go to the top of its project at once,
    /// also from under the line of the older ones, and back to its time as
    /// they unpin it.
    #[test]
    fn a_row_that_is_pinned_or_unpinned_moves_at_once() {
        let case = "case\ta pin moves a row at once\nproject\ta\t10m\t-\nrow\ta\ta1\t10m\t-\nrow\ta\ta2\t20m\t-\nrow\ta\ta3\t2d\t-\nrow\ta\ta4\t3d\t-\n\
            touch\nlist\ta=a1,a2,+2\nis\ta\ta4\tpin\nlist\ta=a4,a1,a2,a3\nis\ta\ta2\tpin\nlist\ta=a2,a4,a1,a3\nis\ta\ta4\t-\nlist\ta=a2,a1,a3,a4\n";
        assert_eq!(runs(case), (1, 4));
    }

    #[test]
    fn what_a_hand_did_is_there_again_with_the_window() {
        let told = |wrote: u64| vec![Told { key: "a".into(), wrote, rows: vec![Line { key: "a1".into(), wrote, ..Line::default() }], ..Told::default() }];
        let mut order = Order::default();
        order.take(START, &told(START - 60));
        order.touch(START);
        order.shut("a");
        let kept: Vec<(String, Hand)> = order.hands().map(|(key, hand)| (key.clone(), *hand)).collect();
        let mut again = Order::with_hands(kept);
        assert!(!again.take(START + 9, &told(START - 60))[0].open);
        assert!(again.take(START + 9, &told(START + 8))[0].open, "they wrote there");
        assert_eq!(again.hands().count(), 0);
    }
}
