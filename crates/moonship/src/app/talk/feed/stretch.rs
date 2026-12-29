//! What an agent does between two things it says: steps one after another, with
//! no word among them. What is over of them is one line, which opens to them;
//! what goes on stands under it, open. A file edited several times is one row
//! there, which opens to what each of its edits changed.

use super::*;

/// How many rows of what was begun together stay open once some of it is over,
/// until the agent begins something else.
const TOGETHER: usize = 3;

/// A kind of step, in the words of a line that stands for several.
enum Deed {
    Edit,
    Run,
    Agent,
    Read,
    Search,
    Fetch,
    /// A tool of a server, by the server's name.
    Of(String),
    Other,
}

/// What a line says of the steps of one kind.
struct Deeds<'b> {
    kind: Deed,
    /// How many were done, and the files they were done to.
    done: usize,
    files: HashSet<&'b str>,
    /// The same of those that came to nothing: they failed, or were not
    /// allowed.
    tried: usize,
    missed: HashSet<&'b str>,
}

impl Deed {
    fn of(step: &Item) -> Deed {
        match step.str("verb") {
            "edit" => Deed::Edit,
            "run" => Deed::Run,
            "agent" => Deed::Agent,
            "read" => Deed::Read,
            "search" => Deed::Search,
            "fetch" => Deed::Fetch,
            "tool" => step.str("what").split_once(" · ").map_or(Deed::Other, |(server, _)| Deed::Of(visible(server))),
            _ => Deed::Other,
        }
    }

    fn same(&self, other: &Deed) -> bool {
        match (self, other) {
            (Deed::Of(one), Deed::Of(another)) => one == another,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }

    /// What was done comes before what was only looked at.
    fn place(&self) -> usize {
        match self {
            Deed::Edit | Deed::Run | Deed::Agent => 0,
            Deed::Read | Deed::Search | Deed::Fetch | Deed::Of(_) => 1,
            Deed::Other => 2,
        }
    }
}

impl Deeds<'_> {
    /// "edited cache.ts", "tried to read 2 files".
    fn words(&self) -> String {
        let tried = self.done == 0;
        let (n, files) = if tried { (self.tried, &self.missed) } else { (self.done, &self.files) };
        let s = if n == 1 { "" } else { "s" };
        let (did, does, what) = match &self.kind {
            Deed::Edit | Deed::Read => {
                let (did, does) = if matches!(self.kind, Deed::Edit) { ("edited", "edit") } else { ("read", "read") };
                let what = match (files.len(), files.iter().next()) {
                    (1, Some(file)) => name_of(file),
                    (0, _) => format!("{n} file{s}"),
                    (files, _) => of_files(files as u64),
                };
                (did, does, what)
            }
            Deed::Run => ("ran", "run", format!("{n} command{s}")),
            Deed::Agent => ("ran", "run", format!("{n} sub-agent{s}")),
            Deed::Search => return if tried { "tried to search".into() } else { format!("searched{}", times(n).map_or(" once".into(), |times| format!(" {times}"))) },
            Deed::Fetch => ("fetched", "fetch", format!("{n} page{s}")),
            Deed::Of(server) => ("used", "use", times(n).map_or(server.clone(), |times| format!("{server} {times}"))),
            Deed::Other => return of_steps(n),
        };
        if tried { format!("tried to {does} {what}") } else { format!("{did} {what}") }
    }
}

/// "4 times", of more than one.
fn times(n: usize) -> Option<String> {
    (n > 1).then(|| format!("{n} times"))
}

/// The last part of a file's way there.
fn name_of(file: &str) -> String {
    visible(file.rsplit('/').next().unwrap_or(file))
}

/// Whether a step came to something: it is done, goes on or was stopped in
/// it, or its command ended by itself, with whatever code.
fn came_to_something(step: &Item) -> bool {
    !matches!(step.str("state"), "failed" | "refused") || step.j.num("exit").is_some()
}

/// What was done in `steps`, in words: the two kinds that say most, what was
/// done before what was looked at, in the order they began, then how many
/// others there were. A file read or edited more than once is one file, and
/// one alone is named. One thing alone goes by its own words. Thoughts are
/// told where there is nothing else.
pub(super) fn told(steps: &[&Item]) -> String {
    let mut kinds: Vec<Deeds> = vec![];
    for step in steps.iter().filter(|step| step.kind == "step") {
        let kind = Deed::of(step);
        let at = kinds.iter().position(|told| told.kind.same(&kind)).unwrap_or_else(|| {
            kinds.push(Deeds { kind, done: 0, files: HashSet::new(), tried: 0, missed: HashSet::new() });
            kinds.len() - 1
        });
        let told = &mut kinds[at];
        let (n, files) = if came_to_something(step) { (&mut told.done, &mut told.files) } else { (&mut told.tried, &mut told.missed) };
        *n += 1;
        files.extend(names(step).filter(|_| matches!(step.str("verb"), "read" | "edit")));
    }
    let did: Vec<&Item> = steps.iter().copied().filter(|step| step.kind == "step").collect();
    if let [row] = rows(&did, &HashSet::new()).as_slice() {
        let (words, own) = called(row[0]);
        let title = row[0].j.str("title").filter(|_| !own).unwrap_or_default();
        return [title, &visible(&words), &times(row.len()).unwrap_or_default()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    }
    if kinds.is_empty() {
        let thoughts = steps.iter().filter(|step| step.kind == "thought").count();
        return times(thoughts).map_or("Thought".into(), |times| format!("Thought {times}"));
    }
    let mut most: Vec<usize> = (0..kinds.len()).filter(|&at| kinds[at].kind.place() < 2).collect();
    most.sort_by_key(|&at| kinds[at].kind.place());
    most.truncate(2);
    most.sort_unstable();
    let rest: usize = kinds.iter().enumerate().filter(|(at, _)| !most.contains(at)).map(|(_, told)| told.done + told.tried).sum();
    let mut words: Vec<String> = most.iter().map(|&at| kinds[at].words()).collect();
    if rest > 0 {
        words.push(if words.is_empty() { of_steps(rest) } else { format!("{rest} other step{}", if rest == 1 { "" } else { "s" }) });
    }
    first_capital(words.join(", "))
}

fn first_capital(words: String) -> String {
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// The one file an edit went into, once it did.
fn edited(step: &Item) -> Option<&str> {
    let mut files = names(step).filter(|_| step.kind == "step" && step.str("verb") == "edit" && step.str("state") == "done");
    files.next().filter(|_| files.next().is_none())
}

/// Whether nothing was done by `item` that an edit before it and one after it
/// would be apart by: it looked, thought or edited, or was an answer.
fn only_looked(item: &Item) -> bool {
    item.kind != "step" || matches!(item.str("verb"), "read" | "search" | "fetch") || edited(item).is_some()
}

/// The rows of `steps`: one for each, but one for all edits of a file with no
/// command and no other work between them. What is done `now` has rows of its
/// own.
fn rows<'b>(steps: &[&'b Item], now: &HashSet<&str>) -> Vec<Vec<&'b Item>> {
    let mut rows: Vec<Vec<&Item>> = Vec::with_capacity(steps.len());
    // Which row has the edits of a file, since other work was done.
    let mut edits: HashMap<(&str, bool), usize> = HashMap::new();
    for &step in steps {
        let file = edited(step).map(|file| (file, now.contains(step.id.as_str())));
        if let Some(&at) = file.as_ref().and_then(|file| edits.get(file)) {
            rows[at].push(step);
            continue;
        }
        if !only_looked(step) {
            edits.clear();
        }
        edits.extend(file.map(|file| (file, rows.len())));
        rows.push(vec![step]);
    }
    rows
}

/// Which edits have no line of their own, as one goes through a conversation
/// from its beginning: that of the first of its file says it for them.
#[derive(Default)]
pub struct Joined<'a>(HashSet<&'a str>);

impl<'a> Joined<'a> {
    /// Whether `item`, the next one, is such an edit.
    pub fn has(&mut self, item: &'a Item) -> bool {
        if item.inside.is_some() {
            return false;
        }
        if let Some(file) = edited(item) {
            return !self.0.insert(file);
        }
        let goes_on = match item.kind.as_str() {
            "thought" => true,
            "step" => only_looked(item),
            "text" => silent(item),
            "user" => item.str("state") == "waiting",
            "ask" => item.str("state") == "open" || item.str("of") == "allow" && !said_no(item),
            _ => false,
        };
        if !goes_on {
            self.0.clear();
        }
        false
    }
}

/// Which of `rows` stands for item `id`: its own, or of an edit that of all
/// edits of its file.
pub fn row_of(rows: &[Row], conv: &Conversation, id: &str) -> Option<usize> {
    rows.iter().position(|row| row.id == id && !matches!(row.part, 3 | 12 | 16 | hidden::PART)).or_else(|| {
        let (at, file) = (conv.index_of(id)?, edited(conv.get(id)?)?);
        let edits = |row: &Row| matches!(&row.body, Body::Step { what, .. } if row.part == 0 && what == file) && conv.index_of(&row.id).is_some_and(|first| first < at);
        rows.iter().rposition(edits)
    })
}

/// The closed lines among `rows` that may stand for item `id`: the nearest
/// before where it would be, then the nearest after.
pub fn lines_near(rows: &[Row], conv: &Conversation, id: &str) -> Vec<String> {
    let Some(at) = conv.index_of(id) else { return Vec::new() };
    let closed = rows.iter().filter_map(|row| match (&row.act, &row.body) {
        (Some(Act::Run(run)), Body::Fold { open: false, .. } | Body::Step { open: false, .. }) => Some((conv.index_of(&row.id)?, run.clone())),
        _ => None,
    });
    let (before, after): (Vec<_>, Vec<_>) = closed.partition(|(first, _)| *first <= at);
    before.into_iter().last().into_iter().chain(after.into_iter().next()).map(|(_, run)| run).collect()
}

impl<'a> Builder<'a> {
    /// Whether `item` is part of a stretch of steps: one, a thought, or that
    /// the person allowed one. A sub-agent has a row of its own, and where
    /// what worked is hidden, so has what did not.
    pub(super) fn goes_on(&self, item: &Item) -> bool {
        match item.kind.as_str() {
            "thought" => true,
            "step" => !is_agent(item) && (self.opened.shows != Steps::HideWorked || !went_wrong(item) || self.put_right(item)),
            "ask" => item.str("of") == "allow" && item.str("state") == "answered" && !said_no(item) && !decided(item),
            _ => false,
        }
    }

    /// The steps of `items` that are wrong still, by their ids.
    pub(super) fn wrong_in<'b>(&self, items: impl Iterator<Item = &'b &'a Item>) -> HashSet<&'a str>
    where
        'a: 'b,
    {
        mended::wrong(&items.filter(|item| item.kind == "step").map(|item| &item.j).collect::<Vec<_>>())
    }

    /// Whether a step that failed was put right later in its turn.
    pub(super) fn put_right(&self, item: &Item) -> bool {
        mended::bad(&item.j) && !self.wrong.contains(item.id.as_str())
    }

    /// Where those begin that the agent began last, of the steps of a stretch
    /// that is not over: what it began together stands open together, until
    /// it begins others once those are over.
    fn latest(&mut self, steps: &[&'a Item]) -> usize {
        let at = |id: &str| steps.iter().position(|step| step.id == id);
        let on = |step: &&Item| doing(step) && !step.j.flag("background");
        let known = self.cache.latest.get(&steps[0].id).and_then(|(from, seen)| Some((at(from)?, at(seen)?)));
        let from = match known {
            Some((from, seen)) if seen + 1 < steps.len() && !steps[from..=seen].iter().any(on) => seen + 1,
            Some((from, _)) => from,
            None => steps.iter().position(on).unwrap_or(steps.len() - 1),
        };
        self.cache.latest.insert(steps[0].id.clone(), (steps[from].id.clone(), steps[steps.len() - 1].id.clone()));
        from
    }

    /// The rows of a stretch. `live`: its turn runs and nothing came after it
    /// yet. `only`: it is all its opened turn did, which stands open then.
    pub(super) fn stretch(&mut self, steps: &[&'a Item], live: bool, only: bool) {
        let from = if live && self.opened.shows == Steps::Everything { self.latest(steps) } else { steps.len() };
        let now: HashSet<&str> = steps.iter().enumerate().filter(|(k, step)| *k >= from || doing(step)).map(|(_, step)| step.id.as_str()).collect();
        let rows = rows(steps, &now);
        let is_now = |row: &[&Item]| now.contains(row[0].id.as_str());
        // What the person allowed stands as long as what it was asked for
        // does, and is not counted with that.
        let is_work = |row: &[&Item]| row[0].kind != "ask";
        let opened = |step: &&Item| self.opened.steps.contains(&step.id) || self.opened.thoughts.contains(&step.id);
        // The line goes by the first step of them all, whether that stands or
        // is folded: it stays that as one is opened or ends, and as what was
        // thought before it goes.
        let first = steps.iter().copied().find(|step| step.kind == "step").unwrap_or(steps[0]);
        let open = self.opened.runs.contains(&first.id) != self.all;
        let mut many = rows.iter().filter(|row| is_now(row) && is_work(row)).count();
        let stands: Vec<bool> = rows.iter().map(|row| {
            let stands = is_now(row) && (many <= TOGETHER || row.iter().any(|step| doing(step)));
            many -= usize::from(is_now(row) && is_work(row) && !stands);
            // What the person opened stays where they read it; under an open
            // line it is among the others.
            stands || !open && row.iter().any(opened)
        }).collect();
        // One row alone says more than a line in its place, and of what was
        // allowed alone no line tells.
        let folds = || rows.iter().zip(&stands).filter(|(_, stands)| !**stands).map(|(row, _)| row);
        if !only && folds().count() > 1 && folds().any(|row| is_work(row)) {
            let mut over: Vec<&'a Item> = folds().flatten().copied().collect();
            over.sort_by(|a, b| a.at.total_cmp(&b.at));
            let act = Act::Run(first.id.clone());
            let label = self.summed(&first.id, &over, live);
            self.push(first, 3, Kind::Step, 28., 0., self.width, Body::Fold { label, open, warn: false }, Some(act.clone()));
            if !open {
                self.folded(first, &over, &act);
                for (row, _) in rows.iter().zip(&stands).filter(|(_, stands)| **stands) {
                    self.row(row);
                }
                return;
            }
        }
        for row in &rows {
            self.row(row);
        }
    }

    /// One row, of one step or of all edits of a file.
    fn row(&mut self, row: &[&'a Item]) {
        let [first, .., _] = row else {
            row.iter().for_each(|step| self.item(step, 0));
            return;
        };
        let sum = |key: &str| row.iter().filter_map(|edit| edit.j.num(key)).sum::<f64>().max(0.) as u64;
        let mut right: Vec<(String, Ink)> = times(row.len()).map(|times| (times, Ink::Tertiary)).into_iter().collect();
        right.extend(counted(sum("add"), sum("del")).into_iter().map(|(lines, came)| (lines, if came { Ink::Green } else { Ink::Red })));
        // What the first is called, where all are called so.
        let title = first.j.str("title").filter(|title| row.iter().all(|edit| edit.j.str("title") == Some(title)));
        let verb = title.unwrap_or("Edited").to_owned();
        fit(self.width, &verb, &mut right, false);
        let opens = row.iter().any(|edit| !edit.str("diff").is_empty());
        // One that was opened as it stood alone stays open among them.
        let known = row.iter().find(|edit| self.opened.steps.contains(&edit.id));
        let open = opens && known.is_some();
        let what = first.str("what").to_owned();
        let body = Body::Step { icon: Icon::Pencil, ink: Ink::Tertiary, verb, told: false, what, letters: letters("edit"), right, depth: 0, opens, open, spins: false, stop: false, talks: false };
        self.push(first, 0, Kind::Step, 28., 0., self.width, body, opens.then(|| Act::Step(known.unwrap_or(first).id.clone())));
        for edit in row.iter().filter(|edit| open && !edit.str("diff").is_empty()) {
            self.change(edit, 0.);
        }
    }

    /// What went on in the steps folded into the line that begins with
    /// `first`. While the turn runs its words change no quicker than they are
    /// read, however quickly the steps end; it is built anew each second, and
    /// says the newest then.
    fn summed(&mut self, first: &str, steps: &[&Item], live: bool) -> String {
        let label = told(steps) + &of_wrong(steps.iter().filter(|step| self.wrong.contains(step.id.as_str())).count());
        if !live {
            return label;
        }
        if let Some((said, since)) = self.cache.calm.get(first)
            && (*said == label || (0. ..CALM).contains(&(self.now - since)))
        {
            return said.clone();
        }
        self.cache.calm.insert(first.to_owned(), (label.clone(), self.now));
        label
    }
}

/// Whether the person did not allow what a card asked for.
fn said_no(item: &Item) -> bool {
    let choice = item.j.get("answer").and_then(|answer| answer.str("choice")).unwrap_or_default();
    item.j.arr("choices").iter().any(|one| one.str("id") == Some(choice) && one.flag("no"))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{conversation, kinds};
    use crate::chat::js::J;
    use super::*;

    /// A step, a thought or words by what tells it from others.
    fn set(items: &[String], end: &str) -> Conversation {
        let items: String = items.iter().enumerate().map(|(k, item)| format!(r#",{{"id":"s{k}","turn":"t","at":{},{item}}}"#, k + 2)).collect();
        conversation(&[&format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":1{end}}}{items}]}}"#)])
    }

    fn step(verb: &str, title: &str, what: &str, state: &str) -> String {
        format!(r#""kind":"step","verb":"{verb}","title":"{title}","what":"{what}","state":"{state}""#)
    }

    fn read(what: &str) -> String {
        step("read", "Read", what, "done")
    }

    fn edit(what: &str, state: &str) -> String {
        step("edit", "Edited", what, state) + &format!(r#","add":2,"del":1,"diff":"--- a/{what}\n+++ b/{what}\n@@ -1 +1,2 @@\n-one\n+two\n+three\n""#)
    }

    fn ran(command: &str, more: &str) -> String {
        step("run", "Ran", command, "done") + more
    }

    fn says(text: &str) -> String {
        format!(r#""kind":"text","text":"{text}""#)
    }

    fn shown(items: &[String], opened: &Opened, cache: &mut Cache) -> Vec<String> {
        build(&set(items, ""), cache, opened, 600., 0.).rows.iter().map(words).collect()
    }

    /// The line of a turn that runs opens all it did and folds it again,
    /// whatever was opened of it alone, and that stays so once it is over.
    #[test]
    fn one_press_opens_all_steps_of_the_turn_that_runs() {
        let turn = |more: &str| format!(r#"{{"id":"t","kind":"turn","at":1,"began":1000{more}}}"#);
        let texts = |at: usize, text: &str| format!(r#"{{"id":"x{at}","turn":"t","at":{at},{}}}"#, says(text));
        let done = |at: usize, file: &str| format!(r#"{{"id":"s{at}","turn":"t","at":{at},{}}}"#, read(file));
        let items = [turn(""), done(2, "a"), done(3, "b"), texts(4, "One."), done(5, "c"), done(6, "d"), texts(7, "Two.")].join(",");
        let mut conv = Conversation::default();
        conv.apply(&J::parse(&format!(r#"{{"n":1,"set":[{items}],"state":{{"phase":"working"}}}}"#)).unwrap());
        let mut opened = Opened::default();
        let rows = |conv: &Conversation, opened: &Opened| build(conv, &mut Cache::default(), opened, 600., 9000.).rows;
        let said = |rows: &[Row]| rows.iter().map(words).collect::<Vec<_>>();
        let folded = said(&rows(&conv, &opened));
        assert_eq!(folded, ["Working for 8 s", "Read 2 files", "One.", "Read 2 files", "Two."]);
        let act = rows(&conv, &opened)[0].act.clone().unwrap();
        assert_eq!(act, Act::All("t".into()));
        opened.toggle(&act);
        let all = rows(&conv, &opened);
        assert_eq!(all.iter().filter(|row| matches!(row.body, Body::Step { .. })).count(), 4, "{:?}", said(&all));
        assert!(matches!(all[0].body, Body::Fold { open: true, .. }));
        // One of them folds by itself.
        opened.toggle(&Act::Run("s2".into()));
        assert_eq!(rows(&conv, &opened).iter().filter(|row| matches!(row.body, Body::Step { .. })).count(), 2);
        opened.toggle(&Act::Run("s2".into()));
        opened.toggle(&act);
        assert_eq!(said(&rows(&conv, &opened)), folded);
        // One with nothing to fold has a line that does nothing.
        let mut alone = Conversation::default();
        alone.apply(&J::parse(&format!(r#"{{"n":1,"set":[{},{}],"state":{{"phase":"working"}}}}"#, turn(""), done(2, "a"))).unwrap());
        assert_eq!(rows(&alone, &Opened::default())[0].act, None);
    }

    /// Ported in part from T3 Code (MIT):
    /// `packages/client-runtime/src/work-log/presentation.test.ts`.
    #[test]
    fn a_line_says_what_was_done_and_only_tried_where_nothing_came_of_it() {
        let told = |steps: &[String]| {
            let c = set(steps, "");
            told(&c.items.iter().filter(|item| item.kind != "turn").collect::<Vec<_>>())
        };
        let doing = |file: &str| step("edit", "Editing", file, "doing");
        for (steps, words) in [
            (vec![read("src/a.rs"), read("src/a.rs"), read("src/b.rs")], "Read 2 files"),
            (vec![edit("a", "failed"), edit("b", "refused"), edit("a", "failed")], "Tried to edit 2 files"),
            (vec![edit("a", "failed"), edit("b", "failed"), edit("a", "done")], "Edited a"),
            (vec![doing("a"), edit("b", "stopped"), edit("c", "done")], "Edited 3 files"),
            (vec![ran("make", r#","exit":1"#), step("run", "Ran", "ls", "refused")], "Ran 1 command"),
            (vec![step("run", "Ran", "make", "refused"), read("a")], "Tried to run 1 command, read a"),
            // What was done before what was looked at, in the order it began.
            (vec![read("a"), step("search", "Searched", "x", "done"), ran("make", ""), edit("src/b.rs", "done"), step("fetch", "Fetched", "https://example.com", "done")], "Ran 1 command, edited b.rs, 3 other steps"),
            (vec![read("a"), step("search", "Searched", "x", "done"), step("search", "Searched", "y", "done"), ran("make", "")], "Read a, ran 1 command, 2 other steps"),
            (vec![step("tool", "Called", "browser · click", "done"), step("tool", "Called", "browser · type", "done")], "Used browser 2 times"),
            (vec![step("tool", "Looked for tools", "x", "done"), step("tool", "Used a skill", "y", "done")], "2 steps"),
            // One thing alone goes by its own words, whatever was thought.
            (vec![r#""kind":"thought","text":"Hm.","ms":9000"#.into(), ran("make", r#","about":"Build it""#)], "Build it"),
            (vec![edit("src/a.rs", "done"), read("src/a.rs"), edit("src/a.rs", "done")], "Edited a.rs, read a.rs"),
            (vec![edit("src/a.rs", "done"), edit("src/a.rs", "done")], "Edited src/a.rs 2 times"),
            (vec![r#""kind":"thought","text":"Hm.","ms":9000"#.into(), r#""kind":"thought","text":"So.","ms":9000"#.into()], "Thought 2 times"),
        ] {
            assert_eq!(told(&steps), words, "{steps:?}");
        }
    }

    #[test]
    fn a_file_edited_several_times_is_one_row_with_the_sum_that_opens_to_each_change() {
        let edits = [edit("src/search.ts", "done"), edit("src/search.ts", "done"), read("src/list.ts"), edit("src/search.ts", "done"), edit("src/cache.ts", "done")];
        let mut opened = Opened::default();
        opened.turns.insert("t".into());
        let of = |items: &[String], opened: &Opened| build(&set(items, r#","ms":9000,"end":"done""#), &mut Cache::default(), opened, 600., 0.);
        let rows = |items: &[String], opened: &Opened| of(items, opened).rows.iter().map(words).collect::<Vec<_>>();
        assert_eq!(rows(&edits, &opened)[1..], ["Edited src/search.ts 3 times +6 −3", "Read src/list.ts", "Edited src/cache.ts +2 −1"]);
        // What a command said between them keeps its place.
        let tested = [edit("src/search.ts", "done"), ran("make test", r#","exit":1"#), edit("src/search.ts", "done")];
        assert_eq!(rows(&tested, &opened)[1..], ["Edited src/search.ts +2 −1", "Ran make test exit 1", "Edited src/search.ts +2 −1"]);
        // One that did not fit is told for itself.
        let missed = [edit("src/search.ts", "done"), step("edit", "Editing", "src/search.ts", "failed"), edit("src/search.ts", "done")];
        assert_eq!(rows(&missed, &opened)[1..].len(), 3);
        opened.steps.insert("s0".into());
        let built = of(&edits, &opened);
        let changes: Vec<&str> = built.rows.iter().filter(|row| matches!(row.body, Body::Change { .. })).map(|row| row.id.as_str()).collect();
        assert_eq!(changes, ["s0", "s1", "s3"]);
    }

    #[test]
    fn what_is_over_is_one_line_while_a_turn_runs_and_what_goes_on_stands_under_it() {
        let (opened, mut cache) = (Opened::default(), Cache::default());
        let doing = |what: &str| step("read", "Reading", what, "doing");
        let mut items = vec![ran("ls", ""), doing("a.rs"), doing("b.rs")];
        // One thing that is over is its own row.
        assert_eq!(shown(&items, &opened, &mut cache), ["Ran ls", "Reading a.rs", "Reading b.rs"]);
        // What it began together stands together, until it begins something
        // else: nothing moves as one after another ends.
        items[1] = read("a.rs");
        assert_eq!(shown(&items, &opened, &mut cache), ["Ran ls", "Read a.rs", "Reading b.rs"]);
        items[2] = read("b.rs");
        assert_eq!(shown(&items, &opened, &mut cache), ["Ran ls", "Read a.rs", "Read b.rs"]);
        items.push(doing("c.rs"));
        assert_eq!(shown(&items, &opened, &mut cache), ["Ran 1 command, read 2 files", "Reading c.rs"]);
        items[3] = read("c.rs");
        items.push(step("run", "Running", "make", "doing"));
        assert_eq!(shown(&items, &opened, &mut cache)[1..], ["Running make"]);
        // Once its agent says something all of it is over.
        items[4] = ran("make", "");
        items.push(says("Now the list."));
        items.push(doing("d.rs"));
        assert_eq!(shown(&items, &opened, &mut Cache::default()), ["Ran 2 commands, read 3 files", "Now the list.", "Reading d.rs"]);
    }

    /// Steps that end one after another within a second leave the line over
    /// them as it is; it says all of them once it was read, or they are over.
    #[test]
    fn the_line_over_a_running_turns_steps_changes_no_quicker_than_it_is_read() {
        let mut cache = Cache::default();
        let mut says = |reads: usize, now: f64, end: &str| {
            let items: Vec<String> = (0..reads).map(|n| read(&format!("{n}.rs"))).chain([step("read", "Reading", "next.rs", "doing")]).collect();
            let opened = Opened { turns: ["t".to_owned()].into(), ..Opened::default() };
            let built = build(&set(&items, end), &mut cache, &opened, 600., now);
            built.rows.iter().map(words).find(|said| said.starts_with("Read ")).unwrap()
        };
        assert_eq!(says(2, 10_000., ""), "Read 2 files");
        assert_eq!(says(3, 10_600., ""), "Read 2 files");
        assert_eq!(says(4, 11_000., ""), "Read 2 files");
        assert_eq!(says(5, 11_600., ""), "Read 5 files");
        assert_eq!(says(6, 11_700., ""), "Read 5 files");
        // Once they are over it says no less than all.
        assert_eq!(says(7, 11_800., r#","ms":9000,"end":"done""#), "Read 0.rs");
    }

    #[test]
    fn many_steps_at_once_stand_while_they_go_on_and_a_server_does_not_keep_the_others_open() {
        let mut cache = Cache::default();
        let mut items: Vec<String> = (0..6).map(|n| step("read", "Reading", &format!("{n}.rs"), "doing")).collect();
        assert_eq!(shown(&items, &Opened::default(), &mut cache).len(), 6);
        for (n, item) in items.iter_mut().enumerate().take(5) {
            *item = read(&format!("{n}.rs"));
        }
        assert_eq!(shown(&items, &Opened::default(), &mut cache), ["Read 3 files", "Read 3.rs", "Read 4.rs", "Reading 5.rs"]);
        let serves = step("run", "Running", "npm run dev", "doing") + r#","background":true"#;
        let items = [serves, read("a.rs"), read("b.rs"), step("read", "Reading", "c.rs", "doing")];
        assert_eq!(shown(&items, &Opened::default(), &mut Cache::default()), ["Read 2 files", "Running npm run dev", "Reading c.rs"]);
    }

    /// While its tests run an agent goes on editing one file: a row for all
    /// that was edited meanwhile, and none more with each edit.
    #[test]
    fn a_file_edited_again_and_again_while_something_runs_is_one_row_too() {
        let mut cache = Cache::default();
        let runs = step("run", "Running", "make test", "doing");
        let doing = step("edit", "Editing", "a.rs", "doing");
        let mut items = vec![read("a.rs"), read("b.rs"), edit("a.rs", "done"), runs];
        let mut now = |items: &[String]| shown(items, &Opened::default(), &mut cache);
        assert_eq!(now(&items), ["Read 2 files, edited a.rs", "Running make test"]);
        items.push(doing.clone());
        assert_eq!(now(&items), ["Read 2 files, edited a.rs", "Running make test", "Editing a.rs"]);
        for times in ["", " 2 times", " 3 times", " 4 times", " 5 times"] {
            *items.last_mut().unwrap() = edit("a.rs", "done");
            let n = items.len() - 4;
            assert_eq!(now(&items), ["Read 2 files, edited a.rs".to_owned(), "Running make test".into(), format!("Edited a.rs{times} +{} −{n}", n * 2)]);
            items.push(doing.clone());
            assert_eq!(now(&items).len(), 4);
        }
    }

    #[test]
    fn what_the_person_opened_stays_where_they_read_it() {
        let mut opened = Opened::default();
        opened.steps.insert("s0".into());
        let items = [ran("ls", r#","out":"a.rs""#), read("a.rs"), read("b.rs"), says("Found it."), step("read", "Reading", "c.rs", "doing")];
        assert_eq!(shown(&items, &opened, &mut Cache::default()), ["Read 2 files", "Ran ls", "a.rs", "Found it.", "Reading c.rs"]);
    }

    /// The line goes by the first step of all it is over, whatever becomes of
    /// that: a press on it, or its end, shuts nothing.
    #[test]
    fn an_opened_line_stays_open_as_a_step_under_it_is_opened_or_ends() {
        let items = [ran("ls", r#","out":"a.rs""#), read("a.rs"), ran("make", r#","out":"ok""#), says("Found it."), step("read", "Reading", "c.rs", "doing")];
        let of = |items: &[String], opened: &Opened| build(&set(items, ""), &mut Cache::default(), opened, 600., 0.);
        let line = |built: &Built| built.rows.iter().find(|row| row.part == 3).map(|row| (words(row), row.act.clone().unwrap())).unwrap();
        let mut opened = Opened::default();
        opened.toggle(&line(&of(&items, &opened)).1);
        let under = |opened: &Opened| of(&items, opened).rows.iter().map(words).collect::<Vec<_>>();
        assert_eq!(under(&opened)[..4], ["Ran 2 commands, read a.rs", "Ran ls", "Read a.rs", "Ran make"]);
        for step in ["s0", "s2"] {
            opened.toggle(&Act::Step(step.into()));
        }
        assert_eq!(under(&opened)[..6], ["Ran 2 commands, read a.rs", "Ran ls", "a.rs", "Read a.rs", "Ran make", "ok"]);
        // A server stands by itself until it ends, and is the first of them
        // then.
        let serves = |state: &str| step("run", "Running", "npm run dev", state) + r#","background":true"#;
        let mut items = [serves("doing"), read("a.rs"), read("b.rs"), says("It runs."), step("read", "Reading", "c.rs", "doing")];
        let mut opened = Opened::default();
        opened.toggle(&line(&of(&items, &opened)).1);
        assert_eq!(of(&items, &opened).rows.iter().map(words).collect::<Vec<_>>()[..4], ["Read 2 files", "Running npm run dev", "Read a.rs", "Read b.rs"]);
        items[0] = serves("done");
        assert_eq!(of(&items, &opened).rows.iter().map(words).collect::<Vec<_>>()[..4], ["Ran 1 command, read 2 files", "Running npm run dev", "Read a.rs", "Read b.rs"]);
    }

    /// Its agent edits a file again and again. The newest stands for itself,
    /// and is one of all those edits once another step begins.
    #[test]
    fn a_change_that_is_read_stays_open_as_its_edit_joins_those_before_it() {
        let mut items = vec![edit("a.rs", "done"), edit("a.rs", "done"), step("read", "Reading", "b.rs", "doing"), edit("a.rs", "done")];
        let mut cache = Cache::default();
        let mut opened = Opened::default();
        let mut rows = |items: &[String], opened: &Opened| build(&set(items, ""), &mut cache, opened, 600., 0.).rows;
        let of = |rows: &[Row]| rows.iter().filter(|row| row.part < 2).map(|row| (row.id.clone(), words(row).lines().next().unwrap_or_default().to_owned())).collect::<Vec<_>>();
        opened.toggle(&Act::Step("s3".into()));
        let line = |id: &str, words: &str| (id.to_owned(), words.to_owned());
        assert_eq!(of(&rows(&items, &opened)), [line("s0", "Edited a.rs 2 times +4 −2"), line("s2", "Reading b.rs"), line("s3", "Edited a.rs +2 −1"), line("s3", "1 − one")]);
        items[2] = read("b.rs");
        items.push(step("run", "Running", "make", "doing"));
        let now = rows(&items, &opened);
        assert_eq!(of(&now), [line("s0", "Edited a.rs 3 times +6 −3"), line("s0", "1 − one"), line("s1", "1 − one"), line("s3", "1 − one"), line("s2", "Read b.rs"), line("s4", "Running make")]);
        // The press on it is for the one that was opened: it shuts.
        opened.toggle(now[0].act.as_ref().unwrap());
        assert_eq!(rows(&items, &opened).iter().map(words).collect::<Vec<_>>(), ["Edited a.rs, read b.rs", "Running make"]);
    }

    /// Three commands at once, each allowed by the person: what they allowed
    /// is no thought, and stands as long as what it is of.
    #[test]
    fn what_was_allowed_is_told_with_what_it_was_asked_for_and_never_alone() {
        let allowed = |command: &str| format!(r#""kind":"ask","of":"allow","state":"answered","title":"Run this?","code":"{command}","choices":[{{"id":"yes","name":"Allow"}},{{"id":"no","name":"Don’t Allow","no":true}}],"answer":{{"choice":"yes"}}"#);
        let runs = |command: &str, state: &str| step("run", if state == "doing" { "Running" } else { "Ran" }, command, state);
        let of = |states: [&str; 3]| -> Vec<String> { ["make", "make lint", "make test"].iter().zip(states).map(|(command, state)| runs(command, state)).chain(["make", "make lint", "make test"].map(allowed)).collect() };
        let (opened, mut cache) = (Opened::default(), Cache::default());
        let mut now = |items: &[String]| -> Vec<String> { shown(items, &opened, &mut cache).iter().map(|row| row.trim_end_matches([' ', '·']).to_owned()).collect() };
        let cards = ["Allowed make", "Allowed make lint", "Allowed make test"];
        assert_eq!(now(&of(["doing"; 3])), [&["Running make", "Running make lint", "Running make test"][..], &cards].concat());
        assert_eq!(now(&of(["done", "doing", "doing"])), [&["Ran make", "Running make lint", "Running make test"][..], &cards].concat());
        let mut items = of(["done"; 3]);
        assert_eq!(now(&items), [&["Ran make", "Ran make lint", "Ran make test"][..], &cards].concat());
        items.push(step("read", "Reading", "a.rs", "doing"));
        assert_eq!(now(&items), ["Ran 3 commands", "Reading a.rs"]);
        // Asked before the steps are told.
        let items: Vec<String> = ["make", "make lint"].map(allowed).into_iter().chain([runs("make", "doing"), runs("make lint", "doing")]).collect();
        assert_eq!(shown(&items, &opened, &mut Cache::default()).iter().map(|row| row.trim_end_matches([' ', '·'])).collect::<Vec<_>>(), [&cards[..2], &["Running make", "Running make lint"]].concat());
    }

    #[test]
    fn a_turn_opened_has_a_line_for_each_stretch_and_the_steps_themselves_where_there_is_one() {
        let of = |items: &[String], runs: &[&str]| {
            let mut opened = Opened { runs: runs.iter().map(|run| (*run).to_owned()).collect(), ..Opened::default() };
            opened.turns.insert("t".into());
            kinds(&build(&set(items, r#","ms":9000,"end":"done""#), &mut Cache::default(), &opened, 600., 0.))[1..].to_vec()
        };
        let one = [read("a.rs"), ran("make", ""), says("Done.")];
        assert_eq!(of(&one, &[]), ["step Read a.rs", "step Ran make", "text", "foot"]);
        let two = [read("a.rs"), ran("make", ""), says("It does not build."), edit("a.rs", "done"), ran("make", ""), says("Done.")];
        assert_eq!(of(&two, &[]), ["fold Read a.rs, ran 1 command", "text", "fold Edited a.rs, ran 1 command", "text", "foot"]);
        assert_eq!(of(&two, &["s3"]), ["fold Read a.rs, ran 1 command", "text", "fold Edited a.rs, ran 1 command open", "step Edited a.rs", "step Ran make", "text", "foot"]);
    }

    #[test]
    fn a_failure_is_red_only_while_it_is_the_last_word_on_what_failed() {
        let inks = |items: &[String], opened: &Opened| {
            let built = build(&set(items, ""), &mut Cache::default(), opened, 600., 0.);
            let ends = built.rows.iter().filter_map(|row| match &row.body {
                Body::Step { ink, right, .. } => right.iter().find(|(said, _)| said.starts_with("exit")).map(|(_, end)| (*ink, *end)),
                _ => None,
            });
            (ends.collect::<Vec<_>>(), built.rows.iter().map(words).filter(|said| said.ends_with(" failed")).collect::<Vec<_>>())
        };
        let (failed, passed) = (ran("./test.sh", r#","exit":1"#), ran("./test.sh", r#","exit":0"#));
        let mut opened = Opened::default();
        opened.runs.insert("s0".into());
        let red = (Ink::Red, Ink::Red);
        let quiet = (Ink::Tertiary, Ink::Tertiary);
        let more = [edit("a.rs", "done"), read("b.rs")];
        let with = |last: &String| [failed.clone(), more[0].clone(), more[1].clone(), last.clone(), says("So.")];
        assert_eq!(inks(&with(&read("c.rs")), &opened), (vec![red], vec!["Ran 1 command, edited a.rs, 2 other steps · 1 failed".to_owned()]));
        assert_eq!(inks(&with(&passed), &opened), (vec![quiet], vec![]));
        assert_eq!(inks(&with(&failed), &opened).0, [quiet, red]);
    }
}
