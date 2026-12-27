//! In which order the list stands, and which of its drawers are open: by
//! when the person last wrote, made anew only while nobody uses the window.
//! It knows no computer and draws nothing: `docs/cases/order.txt` says what
//! it does, and the iPhone and Android do the same.
use std::collections::{HashMap, HashSet};

/// Untouched for so long, the order is made anew.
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
    /// When the person last wrote in it and last looked at it, by this
    /// computer's clock: 0 where that is not known.
    pub wrote: u64,
    pub looked: u64,
    pub rows: Vec<Line>,
    /// It has Terminals open and no agent.
    pub shells: bool,
}

/// A piece of work or an agent in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub key: String,
    pub wrote: u64,
    pub looked: u64,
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
    pinned: bool,
    wrote: u64,
    rows: Vec<String>,
    /// When each row was last written in, as it was told last.
    last: HashMap<String, u64>,
    /// Those that are pinned, as it was told last.
    pinned_rows: HashSet<String>,
    older: HashSet<String>,
    /// Nothing goes under the line until the order is made again.
    all: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Order {
    touched: Option<u64>,
    places: Vec<String>,
    drawers: HashMap<String, Drawer>,
    hands: HashMap<String, Hand>,
}

fn since(time: u64, now: u64) -> bool {
    time > 0 && now.saturating_sub(time) < FRESH
}

impl Told {
    /// When it was last written in, as far as that is known.
    pub fn time(&self) -> u64 {
        match (self.wrote, self.looked) {
            (0, looked) => looked,
            (wrote, looked) if self.shells => wrote.max(looked),
            (wrote, _) => wrote,
        }
    }
}

impl Line {
    pub fn time(&self) -> u64 {
        if self.wrote > 0 { self.wrote } else { self.looked }
    }

    fn stays(&self) -> bool {
        self.alive || self.front || self.pinned
    }
}

impl Order {
    /// What a hand did to its drawers before: kept with the window.
    pub fn with_hands(hands: impl IntoIterator<Item = (String, Hand)>) -> Self {
        Self { hands: hands.into_iter().collect(), ..Self::default() }
    }

    pub fn hands(&self) -> impl Iterator<Item = (&String, &Hand)> {
        self.hands.iter()
    }

    /// The person uses the window: from now on the order holds.
    pub fn touch(&mut self, now: u64) {
        self.touched = Some(now);
    }

    /// Whether the order is free to be made anew.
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
        let by: HashMap<&str, &Told> = told.iter().map(|one| (one.key.as_str(), one)).collect();
        self.drawers.retain(|key, _| by.contains_key(key.as_str()));
        if self.free(now) {
            self.make(now, told);
        } else {
            self.hold(now, told, &by);
        }
        self.places
            .iter()
            .filter_map(|key| {
                let (drawer, told) = (self.drawers.get(key)?, by.get(key.as_str())?);
                let (rows, older) = drawer.shown(told);
                Some(Shown { key: key.clone(), open: drawer.open, rows, older })
            })
            .collect()
    }

    /// Makes it anew: every place, every drawer, every line of older rows.
    fn make(&mut self, now: u64, told: &[Told]) {
        // Where two were written in at once the one their computer lists
        // first stands first: the sort keeps the order of equals.
        let mut places: Vec<&Told> = told.iter().filter(|one| !one.pinned).collect();
        places.sort_by_key(|one| std::cmp::Reverse(one.time()));
        self.places = told.iter().filter(|one| one.pinned).chain(places).map(|one| one.key.clone()).collect();
        for one in told {
            let drawer = self.begin(now, one);
            self.drawers.insert(one.key.clone(), drawer);
        }
    }

    /// A drawer as it is when the order is made.
    fn begin(&mut self, now: u64, told: &Told) -> Drawer {
        let hand = self.hands.get(&told.key).copied();
        let open = match hand {
            Some(Hand::Shut(at)) if told.wrote <= at => false,
            Some(Hand::Opened(at)) if since(at, now) => true,
            _ => {
                self.hands.remove(&told.key);
                since(told.time(), now) || told.rows.iter().any(|row| row.alive || row.front)
            }
        };
        let mut rows: Vec<&Line> = told.rows.iter().collect();
        rows.sort_by_key(|row| (!row.pinned, std::cmp::Reverse(row.time())));
        let older = rows.iter().skip(1).filter(|row| !row.stays() && !since(row.time(), now)).map(|row| row.key.clone()).collect();
        Drawer {
            open,
            pinned: told.pinned,
            wrote: told.wrote,
            last: rows.iter().map(|row| (row.key.clone(), row.wrote)).collect(),
            pinned_rows: rows.iter().filter(|row| row.pinned).map(|row| row.key.clone()).collect(),
            rows: rows.iter().map(|row| row.key.clone()).collect(),
            older,
            all: false,
        }
    }

    /// Keeps every place, but for what the person writes in and what was
    /// not there before.
    fn hold(&mut self, now: u64, told: &[Told], by: &HashMap<&str, &Told>) {
        let mut up = Vec::new();
        for one in told {
            let Some(drawer) = self.drawers.get_mut(&one.key) else { continue };
            if one.wrote > drawer.wrote {
                drawer.wrote = one.wrote;
                if !drawer.open {
                    // Written in, a shut drawer is as good as new.
                    self.hands.remove(&one.key);
                    drawer.open = true;
                    drawer.all = false;
                    up.push(one.key.clone());
                }
            }
            drawer.hold(now, one);
        }
        // Pinned or unpinned it is placed as one that was not there.
        let moved: HashSet<String> = told.iter().filter(|one| self.drawers.get(&one.key).is_none_or(|drawer| drawer.pinned != one.pinned)).map(|one| one.key.clone()).collect();
        self.places.retain(|key| by.contains_key(key.as_str()) && !moved.contains(key));
        for one in told.iter().filter(|one| moved.contains(&one.key)) {
            match self.drawers.get_mut(&one.key) {
                Some(drawer) => drawer.pinned = one.pinned,
                None => {
                    let drawer = self.begin(now, one);
                    self.drawers.insert(one.key.clone(), drawer);
                }
            }
            self.place(one, told, by);
        }
        for key in up {
            let Some(one) = by.get(key.as_str()).filter(|one| !one.pinned) else { continue };
            self.places.retain(|place| *place != one.key);
            let at = self.pins(by);
            self.places.insert(at, one.key.clone());
        }
    }

    fn pins(&self, by: &HashMap<&str, &Told>) -> usize {
        self.places.iter().take_while(|key| by.get(key.as_str()).is_some_and(|one| one.pinned)).count()
    }

    /// Before the first one that is older; a pinned one where its computer
    /// lists it among those.
    fn place(&mut self, one: &Told, told: &[Told], by: &HashMap<&str, &Told>) {
        let pins = self.pins(by);
        let at = if one.pinned {
            let nth = |key: &str| told.iter().position(|other| other.key == key);
            self.places[..pins].iter().position(|key| nth(key) > nth(&one.key)).unwrap_or(pins)
        } else {
            let older = |key: &String| by.get(key.as_str()).is_some_and(|other| other.time() < one.time());
            self.places[pins..].iter().position(older).map_or(self.places.len(), |at| pins + at)
        };
        self.places.insert(at, one.key.clone());
    }
}

impl Drawer {
    /// Takes in its rows while the order holds.
    fn hold(&mut self, now: u64, told: &Told) {
        let by: HashMap<&str, &Line> = told.rows.iter().map(|row| (row.key.as_str(), row)).collect();
        self.rows.retain(|key| by.contains_key(key.as_str()));
        for row in &told.rows {
            let before = self.last.insert(row.key.clone(), row.wrote);
            let turned = if row.pinned { self.pinned_rows.insert(row.key.clone()) } else { self.pinned_rows.remove(&row.key) };
            if before.is_some() && turned {
                // Pinned or unpinned it is placed as one that was not there.
                self.older.remove(&row.key);
                self.rows.retain(|key| *key != row.key);
                self.place(row, &by);
            } else if before.is_none() {
                self.place(row, &by);
                if !row.stays() && !since(row.time(), now) && self.rows.first() != Some(&row.key) {
                    self.older.insert(row.key.clone());
                }
            } else if self.older.contains(&row.key) && before.is_some_and(|before| row.wrote > before) {
                self.older.remove(&row.key);
                self.rows.retain(|key| *key != row.key);
                let at = self.pins(&by);
                self.rows.insert(at, row.key.clone());
            } else if row.stays() {
                self.older.remove(&row.key);
            }
        }
        self.last.retain(|key, _| by.contains_key(key.as_str()));
        self.pinned_rows.retain(|key| by.contains_key(key.as_str()));
        self.older.retain(|key| by.contains_key(key.as_str()));
        // Without the row that stood over it the line has all there is.
        if let Some(first) = self.rows.first().filter(|_| self.older.len() == self.rows.len()) {
            self.older.remove(first);
        }
    }

    fn pins(&self, by: &HashMap<&str, &Line>) -> usize {
        self.rows.iter().take_while(|key| by.get(key.as_str()).is_some_and(|row| row.pinned)).count()
    }

    fn place(&mut self, row: &Line, by: &HashMap<&str, &Line>) {
        let from = if row.pinned { 0 } else { self.pins(by) };
        let to = if row.pinned { self.pins(by) } else { self.rows.len() };
        let older = |key: &String| by.get(key.as_str()).is_some_and(|other| other.time() < row.time());
        let at = self.rows[from..to].iter().position(older).map_or(to, |at| from + at);
        self.rows.insert(at, row.key.clone());
    }

    /// Its rows, those under the line at the end, and how many those are.
    fn shown(&self, told: &Told) -> (Vec<String>, usize) {
        debug_assert_eq!(self.rows.len(), told.rows.len());
        let (older, mut rows): (Vec<String>, Vec<String>) = self.rows.iter().cloned().partition(|key| !self.all && self.older.contains(key));
        if older.len() < FEWEST {
            return (self.rows.clone(), 0);
        }
        rows.extend(older.iter().cloned());
        (rows, older.len())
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
            if !matches!(words[0], "case" | "project" | "row" | "new") {
                order.take(now, &told);
            }
            match words[..] {
                ["case", name] => (order, told, now, case, cases) = (Order::default(), vec![], START, name, cases + 1),
                ["project", key, wrote, looked, what] => told.push(Told { key: key.into(), wrote: ago(wrote, now), looked: ago(looked, now), pinned: what == "pin", shells: what == "shells", rows: vec![] }),
                ["row", project, key, wrote, looked, what] => {
                    let mut row = Line { key: key.into(), wrote: ago(wrote, now), looked: ago(looked, now), ..Line::default() };
                    set(&mut row, what);
                    let one = find(&mut told, project);
                    told[one].wrote = told[one].wrote.max(row.wrote);
                    told[one].rows.push(row);
                }
                ["new"] => {}
                ["wait", time] => now += now - ago(time, now),
                ["touch"] => order.touch(now),
                ["write", project, key] => {
                    let one = find(&mut told, project);
                    let row = told[one].rows.iter_mut().find(|row| row.key == key).unwrap();
                    // Two of one second are one after the other.
                    now += 1;
                    (row.wrote, row.looked, told[one].wrote) = (now, now, now);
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

    /// Somebody who pins a row is at the window, where the order holds: they
    /// see it go to the top of its project at once, also from under the line
    /// of the older ones, and back to its time as they unpin it.
    #[test]
    fn a_row_that_is_pinned_or_unpinned_moves_at_once() {
        let case = "case\ta pin moves a row at once\nproject\ta\t10m\t10m\t-\nrow\ta\ta1\t10m\t10m\t-\nrow\ta\ta2\t20m\t20m\t-\nrow\ta\ta3\t2d\t2d\t-\nrow\ta\ta4\t3d\t3d\t-\n\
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
