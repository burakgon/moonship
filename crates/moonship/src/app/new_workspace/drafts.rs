//! What is written for new work and not started, for each project apart: the
//! words, the pictures and files that go with them, and who and what was
//! chosen for them by hand. The words outlive the window, in a file for each
//! project; the rest stays for as long as the window is open.
use super::{Joins, Other, Place};
use crate::app::{kept, new_work::{Aim, LOOSE}, talk::keyed::Key};
use crate::models::Choice;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const KIND: &str = "drafts";

/// Parts the words of several drafts in the file of their project.
const PART: char = '\u{1e}';

/// Said on the page while an earlier draft of its project waits under the
/// one on it.
const EARLIER: &str = "Your earlier draft is kept, and comes back once this one is started or cleared.";

/// What a page is for: a computer's name, and a project's folder there, empty
/// where the page has nothing yet. A new project, a repository and work without
/// a project have words of their own there (`Aim::kept_by`).
pub type Of = (String, String);

/// What was written for one piece of work, as it was left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    pub words: String,
    /// The pictures and files with them, by their paths.
    pub files: Vec<String>,
    /// The keys that have a place in the words: held for as long as the
    /// window is open, and written nowhere (0.54).
    pub keys: Vec<Key>,
    /// The profile chosen by hand, and whether it opens as a chat, where
    /// that was.
    pub profile: Option<String>,
    pub form: Option<bool>,
    pub set: Set,
    /// What it was written for, with where that was to go.
    pub aim: Option<Box<Aim>>,
}

/// How the work is to begin, where that was chosen for it by hand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Set {
    /// The model and effort, by the profile they were chosen for.
    pub choice: Option<(String, Choice)>,
    /// Where it goes and what a new branch goes on from, chosen from the
    /// folder that comes first.
    pub place: Option<(String, Place, Place)>,
    /// The names written for it and its branch.
    pub name: String,
    pub branch: String,
    /// The agents that start beside the one chosen, and the task it was one of
    /// where it came back from a start (0.52).
    pub others: Vec<Other>,
    pub joins: Option<Joins>,
}

impl Draft {
    pub fn nothing(&self) -> bool {
        self.words.trim().is_empty() && self.files.is_empty()
    }

    /// Whether the page says what it said with `other` on it. Its place is
    /// another by then where its project is.
    fn says(&self, other: &Draft) -> bool {
        (&self.words, &self.files, &self.profile, self.form, &self.set.others) == (&other.words, &other.files, &other.profile, other.form, &other.set.others)
    }
}

/// What waits for the page of a project.
#[derive(Default)]
struct Shelf {
    /// Each by its number, the last written last: that comes first.
    drafts: Vec<(u64, Draft)>,
    /// Their words as the file has them, or is to.
    file: String,
    /// Why the file could not be read, where it could not, and when that was
    /// tried last: it is never written over, and the page says so.
    unread: Option<(String, Instant)>,
}

/// The draft that is on the page.
struct Page {
    of: Of,
    id: u64,
    words: String,
    came: Option<Came>,
}

/// A draft that came onto the page with its project, as the heading was
/// changed: left as it came, it stays that project's.
struct Came {
    /// As the project has it, and as the page shows it: with who was chosen
    /// there by hand before there was a word.
    was: Draft,
    shown: Draft,
    hand: Draft,
}

#[derive(Default)]
pub struct Drafts {
    shelves: HashMap<Of, Shelf>,
    page: Option<Page>,
    /// Words that went from one project to another: the first one's file
    /// has them until the second one's does.
    moved: Vec<(Of, Of)>,
    /// The words of work that is not made yet, or could not be: their
    /// project's file has them until it is.
    going: Vec<(Of, String)>,
    /// A window of before kept one draft for all projects. Whether its file
    /// was looked for, and the project that has the words of it now.
    looked: bool,
    before: Option<Of>,
    /// The page put away last: where one goes back to it with nothing written
    /// there, it is the same draft again.
    left: Option<(Of, u64)>,
    /// What a window of before left for a project, or for work without one,
    /// looked for once: by what it is kept by.
    found: HashMap<Of, Option<Of>>,
}

/// What was written for the projects that go to another window, with the
/// draft on the page where that is of one.
#[derive(Default)]
pub struct Drawer {
    shelves: Vec<(Of, Shelf)>,
    page: Option<Page>,
    going: Vec<(Of, String)>,
    before: Option<Of>,
}

/// The number of a new draft: no other has it in any window.
fn number() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

fn file_of(of: &Of) -> Option<PathBuf> {
    kept::path(KIND, &["new work", &of.0, &of.1])
}

fn file_before() -> Option<PathBuf> {
    kept::path(KIND, &["new workspace"])
}

/// What a window of before left for a project, or, where its folder is empty,
/// for work without one on that computer: none where there are no words.
fn left_before((computer, root): &Of) -> Option<Of> {
    let key = if root.is_empty() { format!("{LOOSE}{}", words_of(kept::path(KIND, &["no project", computer]).as_deref()).ok()?) } else { root.clone() };
    let of = (computer.clone(), key);
    words_of(file_of(&of).as_deref()).is_ok_and(|words| !words.trim().is_empty()).then_some(of)
}

/// The words of a file, none where there is none. One that is there and
/// cannot be read is not taken for none; a byte that is no text costs itself.
fn words_of(path: Option<&Path>) -> Result<String, String> {
    let bytes = path.map_or(Ok(None), kept::read)?.unwrap_or_default();
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

impl Drafts {
    /// The page of a project opens, with what was written last for it.
    pub fn open(&mut self, computer: &str, root: &str) -> Draft {
        let of = (computer.to_owned(), root.to_owned());
        self.load(&of);
        let (id, draft) = self.last_of(&of);
        self.page = Some(Page { of: of.clone(), id, words: draft.words.clone(), came: None });
        self.write(&of);
        draft
    }

    /// The page of a project comes back with the words of a start that came
    /// to nothing: the last written there.
    pub fn again(&mut self, computer: &str, root: &str, words: &str) {
        let of = (computer.to_owned(), root.to_owned());
        self.load(&of);
        self.page = Some(Page { of: of.clone(), id: number(), words: words.to_owned(), came: None });
        self.write(&of);
    }

    /// What was written for a repository on its way, or for a folder that was
    /// in no list, is its project's once that is there: what waits by the
    /// names in `was` waits for `of` from now on, under what was written for
    /// that itself.
    pub fn becomes(&mut self, was: &[Of], of: &Of) {
        if was.is_empty() {
            return;
        }
        self.load(of);
        for from in was.iter().filter(|from| *from != of) {
            self.load(from);
            let waits: Vec<_> = self.shelves.get_mut(from).into_iter().flat_map(|shelf| shelf.drafts.extract_if(.., |(_, draft)| !draft.nothing())).collect();
            if !waits.is_empty() {
                self.shelves.entry(of.clone()).or_default().drafts.splice(0..0, waits);
                self.moves(from.clone(), of);
            }
        }
        self.write(of);
    }

    /// Whether something waits for the next page of a project that was written
    /// there and never started, or, where `root` is empty, for that of work
    /// without a project on a computer. What stands on the page now is in
    /// front.
    pub fn waits(&mut self, computer: &str, root: &str) -> bool {
        let written = |shelf: &Shelf| shelf.drafts.iter().any(|(_, draft)| !draft.nothing());
        if root.is_empty() && self.shelves.iter().any(|((of, key), shelf)| of == computer && key.starts_with(LOOSE) && written(shelf)) {
            return true;
        }
        let of = (computer.to_owned(), root.to_owned());
        if let Some(shelf) = self.shelves.get(&of) {
            return written(shelf);
        }
        // Until its page opens here the file alone knows.
        let left = self.found.entry(of).or_insert_with_key(left_before);
        left.as_ref().is_some_and(|of| self.shelves.get(of).is_none_or(written))
    }

    /// Takes out what goes to another window.
    pub fn part(&mut self, goes: impl Fn(&Of) -> bool) -> Drawer {
        self.found.iter_mut().filter(|(of, _)| goes(of)).for_each(|(_, left)| *left = None);
        Drawer {
            shelves: self.shelves.extract_if(|of, _| goes(of)).collect(),
            page: self.page.take_if(|page| goes(&page.of)),
            going: self.going.extract_if(.., |(of, _)| goes(of)).collect(),
            before: self.before.take_if(|of| goes(of)),
        }
    }

    /// Puts it in. The draft on the page is on the one here, or, `left` as
    /// it was, waits for the next page of its project.
    pub fn join(&mut self, drawer: Drawer, left: Option<Draft>) {
        let Drawer { shelves, page, going, before } = drawer;
        let mut twice = Vec::new();
        for (of, mut shelf) in shelves {
            // Read here too meanwhile: what only this window has is under
            // what comes, and the file is as either left it.
            if let Some(own) = self.shelves.remove(&of) {
                let there = |words: &str| shelf.drafts.iter().any(|(_, draft)| draft.words == words) || page.as_ref().is_some_and(|page| page.of == of && page.words == words);
                let others: Vec<_> = own.drafts.into_iter().filter(|(_, draft)| !there(&draft.words)).collect();
                shelf.drafts.splice(0..0, others);
                match words_of(file_of(&of).as_deref()) {
                    Ok(words) => (shelf.file, shelf.unread) = (words, None),
                    Err(why) => shelf.unread = Some((why, Instant::now())),
                }
                twice.push(of.clone());
            }
            self.shelves.insert(of, shelf);
        }
        self.going.extend(going);
        self.before = before.or(self.before.take());
        match (page, left) {
            (Some(page), Some(left)) => {
                self.lay(&page.of, page.id, left);
                twice.push(page.of);
            }
            (page, _) => self.page = page.or(self.page.take()),
        }
        twice.iter().for_each(|of| self.write(of));
    }

    /// The page says `now`, and its heading may name another project: what
    /// was written goes along with it. Where nothing was, or what came with
    /// the last project is as it came, that stays there, and what the new
    /// one has is what the page goes on with.
    pub fn follow(&mut self, computer: &str, root: &str, now: impl FnOnce() -> Draft) -> Option<Draft> {
        if self.page.as_ref().is_none_or(|page| page.of.0 == computer && page.of.1 == root) {
            return None;
        }
        let now = now();
        let mut page = self.page.take()?;
        let of = (computer.to_owned(), root.to_owned());
        self.load(&of);
        let left = page.came.take().filter(|came| came.shown.says(&now));
        if left.is_none() && !now.nothing() {
            self.page = Some(Page { of: of.clone(), id: page.id, words: now.words, came: None });
            self.moves(page.of, &of);
            self.write(&of);
            return None;
        }
        let hand = match left {
            Some(came) => {
                self.lay(&page.of, page.id, came.was);
                came.hand
            }
            None => Draft { words: String::new(), files: Vec::new(), ..now },
        };
        self.write(&page.of);
        let (id, was) = self.last_of(&of);
        let set = if was.nothing() && was.set == Set::default() { hand.set.clone() } else { was.set.clone() };
        let shown = Draft { profile: was.profile.clone().or_else(|| hand.profile.clone()), form: was.form.or(hand.form), set, ..was.clone() };
        let came = (!was.nothing()).then(|| Came { was, shown: shown.clone(), hand });
        self.page = Some(Page { of: of.clone(), id, words: shown.words.clone(), came });
        self.write(&of);
        Some(shown)
    }

    /// Keeps the words as the page has them, as typing does.
    pub fn keep(&mut self, words: &str) {
        let Some(page) = self.page.as_mut().filter(|page| page.words != words) else { return };
        page.words = words.to_owned();
        let of = page.of.clone();
        self.write(&of);
    }

    /// The page is put away: what is on it is there the next time its
    /// project's opens.
    pub fn close(&mut self, now: Draft) {
        let Some(page) = self.page.take() else { return };
        if !now.nothing() {
            self.keep_loose(&page.of);
        }
        self.left = Some((page.of.clone(), page.id));
        self.lay(&page.of, page.id, now);
        self.write(&page.of);
    }

    /// The folder of the last draft that was left on a computer without a
    /// project: its next page is in that.
    pub fn loose_left(&mut self, computer: &str) -> Option<String> {
        let left = |shelf: &Shelf| shelf.drafts.iter().filter(|(_, draft)| !draft.nothing()).map(|(id, _)| *id).max();
        let here = self.shelves.iter().filter(|((of, key), _)| of == computer && key.starts_with(LOOSE)).filter_map(|((_, key), shelf)| Some((left(shelf)?, key.clone()))).max();
        if let Some((_, key)) = here {
            return Some(key[LOOSE.len()..].to_owned());
        }
        // One of before this window.
        let folder = words_of(kept::path(KIND, &["no project", computer]).as_deref()).ok()?;
        let of = (computer.to_owned(), format!("{LOOSE}{folder}"));
        self.load(&of);
        self.shelves.get(&of).and_then(left).map(|_| folder)
    }

    /// Where work without a project was left last on a computer, for the
    /// windows after this one.
    fn keep_loose(&self, of: &Of) {
        if let Some(folder) = of.1.strip_prefix(LOOSE)
            && let Some(path) = kept::path(KIND, &["no project", &of.0])
        {
            kept::later(&path, folder.as_bytes().to_vec(), None);
        }
    }

    /// The page's work is on its way: what was written for it is no draft
    /// any more, and stays in the file until it is made.
    pub fn sent(&mut self) {
        let Some(page) = self.page.take() else { return };
        if !page.words.trim().is_empty() {
            self.going.push((page.of.clone(), page.words));
        }
        self.write(&page.of);
    }

    /// The words of all that is on its way, or could not be made.
    pub fn going(&mut self, now: Vec<(Of, String)>) {
        if self.going == now {
            return;
        }
        let was = std::mem::replace(&mut self.going, now);
        let mut all: Vec<Of> = was.iter().chain(&self.going).map(|(of, _)| of.clone()).collect();
        all.sort();
        all.dedup();
        for of in all {
            self.load(&of);
            self.write(&of);
        }
    }

    /// The draft on the page, by its project and its number, which it keeps
    /// while it goes to others: what comes late for it is known by that.
    pub fn on_page(&self) -> Option<(Of, u64)> {
        self.page.as_ref().map(|page| (page.of.clone(), page.id))
    }

    /// Pictures and files asked for on a page that is not there any more:
    /// they are with its words the next time.
    pub fn add_files(&mut self, (of, id): (Of, u64), chosen: &[String]) {
        // A folder does not go: it is named in the words.
        let (folders, files): (Vec<String>, Vec<String>) = chosen.iter().cloned().partition(|path| std::path::Path::new(path).is_dir());
        let named: String = folders.iter().map(|path| format!("{} ", crate::app::talk::mentions::at(path))).collect();
        let there = self.shelves.values_mut().flat_map(|shelf| &mut shelf.drafts).find(|(known, _)| *known == id);
        match there {
            Some((_, draft)) => {
                draft.files.extend(files);
                if !named.is_empty() {
                    let apart = if draft.words.is_empty() || draft.words.ends_with(char::is_whitespace) { "" } else { " " };
                    draft.words.push_str(&format!("{apart}{named}"));
                }
            }
            None => self.lay(&of, id, Draft { files, words: named, ..Draft::default() }),
        }
    }

    /// Words said on a page that was put away meanwhile: they end its draft
    /// the next time, wherever that waits by then.
    pub fn add_words(&mut self, (of, id): (Of, u64), said: &str) {
        let there = self.shelves.iter_mut().find_map(|(of, shelf)| Some((of.clone(), shelf.drafts.iter_mut().find(|(known, _)| *known == id)?)));
        let of = match there {
            Some((of, (_, draft))) => {
                let (lead, _) = crate::app::voice::words::spacing(&draft.words, said, "");
                draft.words += &format!("{lead}{said}");
                of
            }
            None => {
                self.lay(&of, id, Draft { words: said.to_owned(), ..Draft::default() });
                of
            }
        };
        self.write(&of);
    }

    /// What the page says of what was written before, and whether something
    /// is wrong with it.
    pub fn says(&self) -> Option<(String, bool)> {
        let page = self.page.as_ref()?;
        let shelf = self.shelves.get(&page.of)?;
        if let Some((why, _)) = &shelf.unread {
            return Some((format!("The words written here last time could not be read ({why}): what you write now is not kept until they can be."), true));
        }
        if let Some(why) = file_of(&page.of).filter(|_| !page.words.trim().is_empty()).and_then(|file| kept::why_failed(&file)) {
            return Some((format!("These words can’t be kept in case Moonship quits ({why}). It is tried again by itself."), true));
        }
        shelf.drafts.iter().any(|(_, draft)| !draft.nothing()).then(|| (EARLIER.to_owned(), false))
    }

    /// Reads the file under the page again now and then where it could not be
    /// read: what is in it waits under what was written since. In how long it
    /// is to be tried the next time.
    pub fn read_again(&mut self) -> Option<Duration> {
        let of = self.page.as_ref()?.of.clone();
        let tried = |shelves: &HashMap<Of, Shelf>| shelves.get(&of)?.unread.as_ref().map(|(_, tried)| tried.elapsed());
        if let Some(left) = kept::ASKED_AGAIN.checked_sub(tried(&self.shelves)?) {
            return Some(left);
        }
        self.load(&of);
        self.write(&of);
        tried(&self.shelves).map(|_| kept::ASKED_AGAIN)
    }

    /// Reads what a project's file has, once: one that could not be read is
    /// tried again each time.
    fn load(&mut self, of: &Of) {
        if self.shelves.get(of).is_some_and(|shelf| shelf.unread.is_none()) {
            return;
        }
        let mut shelf = Shelf::default();
        match words_of(file_of(of).as_deref()) {
            Ok(words) => shelf.file = words,
            Err(why) => shelf.unread = Some((why, Instant::now())),
        }
        let mut read: Vec<String> = shelf.file.rsplit(PART).filter(|words| !words.trim().is_empty()).map(str::to_owned).collect();
        // The one draft of a window of before is of the project whose page
        // opens first.
        if !std::mem::replace(&mut self.looked, true) {
            match words_of(file_before().as_deref()) {
                Ok(words) if words.trim().is_empty() => {}
                Ok(words) => {
                    read.push(words);
                    self.before = Some(of.clone());
                }
                Err(why) => {
                    // It is looked for again with the other one.
                    self.looked = false;
                    shelf.unread = shelf.unread.or(Some((why, Instant::now())));
                }
            }
        }
        shelf.drafts.extend(read.into_iter().map(|words| (number(), Draft { words, ..Draft::default() })));
        // Written here while the file could not be read.
        shelf.drafts.extend(self.shelves.remove(of).into_iter().flat_map(|shelf| shelf.drafts));
        self.shelves.insert(of.clone(), shelf);
    }

    /// What was written last for a project, or a new draft: the same one with
    /// nothing in it, where that was put away last.
    fn last_of(&mut self, of: &Of) -> (u64, Draft) {
        let left = self.left.take().filter(|(was, _)| was == of);
        self.shelves.get_mut(of).and_then(|shelf| shelf.drafts.pop()).unwrap_or_else(|| (left.map_or_else(number, |(_, id)| id), Draft::default()))
    }

    /// Puts a draft over the others of its project. One without words is
    /// only kept for who was chosen, where there is no other.
    fn lay(&mut self, of: &Of, id: u64, draft: Draft) {
        let drafts = &mut self.shelves.entry(of.clone()).or_default().drafts;
        drafts.retain(|(_, known)| !known.nothing());
        if !draft.nothing() || drafts.is_empty() && (draft.profile.is_some() || draft.form.is_some() || draft.set != Set::default()) {
            drafts.push((id, draft));
        }
    }

    fn moves(&mut self, from: Of, to: &Of) {
        if from != *to {
            self.moved.push((from, to.clone()));
        }
    }

    /// Has a project's file written where it says something else, and once
    /// that is on the disk the files of those whose words went on to it.
    fn write(&mut self, of: &Of) {
        self.write_after(of, None);
    }

    fn write_after(&mut self, of: &Of, first: Option<&Path>) {
        let page = self.page.iter().filter(|page| page.of == *of).map(|page| page.words.as_str());
        let there = self.shelves.get(of).into_iter().flat_map(|shelf| shelf.drafts.iter().rev()).map(|(_, draft)| draft.words.as_str());
        let going = self.going.iter().filter(|(to, _)| to == of).map(|(_, words)| words.as_str());
        let words: Vec<String> = page.chain(there).chain(going).filter(|words| !words.trim().is_empty()).map(|words| words.replace(PART, " ")).collect();
        let words = words.join(&PART.to_string());
        let Some(shelf) = self.shelves.get_mut(of).filter(|shelf| shelf.unread.is_none()) else { return };
        let Some(path) = file_of(of) else { return };
        if words != shelf.file {
            kept::later(&path, words.clone().into_bytes(), first);
            shelf.file = words;
        }
        if self.before.take_if(|before| *before == *of).is_some()
            && let Some(before) = file_before()
        {
            kept::later(&before, Vec::new(), Some(&path));
        }
        let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.moved).into_iter().partition(|(_, to)| to == of);
        self.moved = rest;
        for (from, _) in here {
            self.write_after(&from, Some(&path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for what a test keeps.
    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("moonship-drafts-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
            Self(folder)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            kept::settle();
            kept::TESTS.with(|t| *t.borrow_mut() = None);
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn words(words: &str) -> Draft {
        Draft { words: words.into(), ..Draft::default() }
    }

    /// The words of a project's next page in a window opened now.
    fn next(root: &str) -> String {
        Drafts::default().open("local", root).words
    }

    fn kept_words(root: &str) -> PathBuf {
        file_of(&("local".into(), root.into())).unwrap()
    }

    fn earlier(drafts: &Drafts) -> bool {
        drafts.says() == Some((EARLIER.to_owned(), false))
    }

    /// The words that wait for a page, the first to come first, as the next
    /// window finds them.
    fn waiting(computer: &str, key: &str) -> Vec<String> {
        let words = words_of(file_of(&(computer.to_owned(), key.to_owned())).as_deref()).unwrap();
        words.split(PART).filter(|words| !words.is_empty()).map(str::to_owned).collect()
    }

    /// Written on its page while a repository was cloned, and left there: the
    /// page of the project has it, and none of it by the clone's name.
    #[test]
    fn what_was_written_for_a_clone_is_its_projects_once_that_is_there() {
        let _home = Home::new("cloned");
        let of = |key: &str| ("local".to_owned(), key.to_owned());
        let (clone, folder, project) = (of("coming:c1"), of("dir:/work/gum"), of("/work/gum"));
        let mut drafts = Drafts::default();
        drafts.open(&clone.0, &clone.1);
        drafts.close(Draft { files: vec!["/tmp/a.png".into()], ..words("Read the README") });
        drafts.becomes(&[clone.clone(), folder.clone()], &project);
        let there = drafts.open(&project.0, &project.1);
        assert_eq!((there.words.as_str(), there.files.len(), earlier(&drafts)), ("Read the README", 1, false));
        assert_eq!((waiting(&project.0, &project.1), waiting(&clone.0, &clone.1)), (vec!["Read the README".to_owned()], vec![]));
        // So it is in a window that was opened since, and nothing is there
        // twice however often its page opens.
        drafts.close(there);
        let mut next = Drafts::default();
        next.becomes(&[clone.clone(), folder.clone()], &project);
        assert_eq!((next.open(&project.0, &project.1).words.as_str(), earlier(&next)), ("Read the README", false));
    }

    /// Of a folder that became a project, where both have words neither is
    /// written over; and so it is with the home folder, which was a project.
    #[test]
    fn what_was_written_before_it_was_a_project_waits_under_what_it_has_itself() {
        let _home = Home::new("became");
        for (was, now) in [("dir:/work/notes", "/work/notes"), ("/Users/ada", "none:")] {
            let of = |key: &str| ("studio".to_owned(), key.to_owned());
            let mut before = Drafts::default();
            before.open("studio", was);
            before.close(words("Sort them"));
            let mut drafts = Drafts::default();
            drafts.open("studio", now);
            drafts.close(words("Write the guide"));
            drafts.becomes(&[of(was)], &of(now));
            assert_eq!((drafts.open("studio", now).words.as_str(), earlier(&drafts)), ("Write the guide", true));
            assert_eq!((waiting("studio", now), waiting("studio", was)), (vec!["Write the guide".to_owned(), "Sort them".to_owned()], vec![]));
            // Started or cleared, that one comes back.
            drafts.sent();
            drafts.going(vec![]);
            assert_eq!((drafts.open("studio", now).words.as_str(), earlier(&drafts)), ("Sort them", false));
        }
    }

    /// What is written for a project goes to the window that has it, with
    /// the draft on the page, and comes back as that closes. What was
    /// written for it here meanwhile is under it: nothing is lost, and
    /// nothing is there twice.
    #[test]
    fn what_is_written_for_a_project_goes_to_another_window_whole_and_back() {
        let _home = Home::new("windows");
        let of = ("local".to_owned(), "/work/orbit".to_owned());
        let kept = || words_of(file_of(&of).as_deref()).unwrap().split(PART).map(str::to_owned).collect::<Vec<_>>();
        let (mut main, mut own) = (Drafts::default(), Drafts::default());
        main.open("local", "/work/orbit");
        main.close(words("Write the guide"));
        main.again("local", "/work/orbit", "Fix the scroll");
        let page = main.on_page();
        own.join(main.part(|it| *it == of), None);
        assert_eq!((main.on_page(), own.on_page(), earlier(&own)), (None, page.clone(), true));
        own.keep("Fix the scroll and the bar");
        assert_eq!(kept(), ["Fix the scroll and the bar", "Write the guide"]);

        // The page of the same project was opened here again.
        assert_eq!(main.open("local", "/work/orbit").words, "Fix the scroll and the bar");
        main.close(words("Of the main window"));
        let left = words("Fix the scroll and the bar");
        main.join(own.part(|it| *it == of), Some(left.clone()));
        assert_eq!(kept(), ["Fix the scroll and the bar", "Write the guide", "Of the main window"]);
        assert_eq!(main.open("local", "/work/orbit"), left);
        assert_eq!((main.on_page(), own.on_page()), (page, None));
    }

    #[test]
    fn each_project_keeps_what_was_written_for_it_and_so_does_the_next_window() {
        let _home = Home::new("each");
        let mut drafts = Drafts::default();
        assert_eq!(drafts.open("local", "/work/orbit"), Draft::default());
        drafts.keep("Fix the scroll");
        drafts.close(Draft { files: vec!["/tmp/a.png".into()], profile: Some("codex".into()), form: Some(false), ..words("Fix the scroll") });
        assert_eq!(drafts.open("local", "/work/atlas"), Draft::default(), "the words of one project are no other's");
        drafts.keep("Write the guide");
        // The same folder on another computer is another project.
        drafts.close(words("Write the guide"));
        assert_eq!(drafts.open("studio", "/work/orbit"), Draft::default());
        drafts.close(Draft::default());
        // In this window all of it is there again, in the next one the words.
        let there = drafts.open("local", "/work/orbit");
        assert_eq!((there.words.as_str(), there.files.len(), there.profile.as_deref(), there.form), ("Fix the scroll", 1, Some("codex"), Some(false)));
        assert_eq!((next("/work/orbit"), next("/work/atlas")), ("Fix the scroll".into(), "Write the guide".into()));
        // What was cleared, and what was started and made, is no draft.
        drafts.keep("");
        assert_eq!(next("/work/orbit"), "");
        drafts.close(Draft::default());
        drafts.open("local", "/work/atlas");
        drafts.sent();
        assert_eq!(next("/work/atlas"), "Write the guide", "until it is made its words are kept");
        drafts.going(vec![]);
        assert_eq!(next("/work/atlas"), "");
    }

    #[test]
    fn what_was_written_goes_along_with_the_heading_and_the_other_projects_own_waits_under_it() {
        let _home = Home::new("along");
        let mut drafts = Drafts::default();
        drafts.open("local", "/work/atlas");
        drafts.close(words("Write the guide"));
        drafts.open("local", "/work/orbit");
        drafts.keep("Fix the scroll");
        assert!(!earlier(&drafts));
        assert_eq!(drafts.follow("local", "/work/orbit", || unreachable!()), None);
        assert_eq!(drafts.follow("local", "/work/atlas", || words("Fix the scroll")), None, "the page goes on with its words");
        assert!(earlier(&drafts));
        assert_eq!((next("/work/orbit"), next("/work/atlas")), (String::new(), "Fix the scroll".into()));
        // Started, the one that waited is there the next time; so it is once
        // the words over it are cleared.
        let mut started = Drafts::default();
        assert_eq!(started.open("local", "/work/atlas").words, "Fix the scroll");
        assert!(earlier(&started));
        started.sent();
        started.going(vec![]);
        assert_eq!(started.open("local", "/work/atlas").words, "Write the guide");
        assert!(!earlier(&started));
        started.keep("Write the guide\u{1e}again");
        assert_eq!(next("/work/atlas"), "Write the guide again");
        // The page put away and opened again has the last written.
        drafts.close(words("Fix the scroll"));
        assert_eq!(drafts.open("local", "/work/atlas").words, "Fix the scroll");
        drafts.keep("");
        drafts.close(Draft { profile: Some("codex".into()), ..Draft::default() });
        assert_eq!(drafts.open("local", "/work/atlas"), words("Write the guide"));
    }

    #[test]
    fn a_draft_that_came_with_its_project_stays_there_unless_it_is_written_on() {
        let _home = Home::new("came");
        let mut drafts = Drafts::default();
        for (root, said) in [("/work/atlas", "Write the guide"), ("/work/lumen", "Count the frames")] {
            drafts.open("local", root);
            drafts.close(words(said));
        }
        // With nothing written, the heading shows what each project has;
        // who was chosen by hand stays chosen on the page, and goes to none
        // of them.
        drafts.open("local", "/work/orbit");
        let codex = || Draft { profile: Some("codex".into()), ..Draft::default() };
        let atlas = drafts.follow("local", "/work/atlas", codex).unwrap();
        assert_eq!(atlas, Draft { profile: Some("codex".into()), ..words("Write the guide") });
        let lumen = drafts.follow("local", "/work/lumen", || atlas).unwrap();
        assert_eq!(lumen, Draft { profile: Some("codex".into()), ..words("Count the frames") });
        assert_eq!(drafts.follow("local", "/work/orbit", || lumen), Some(codex()));
        assert_eq!(drafts.shelves[&("local".to_owned(), "/work/atlas".to_owned())].drafts.last().unwrap().1, words("Write the guide"));
        assert_eq!((next("/work/atlas"), next("/work/lumen"), next("/work/orbit")), ("Write the guide".into(), "Count the frames".into(), String::new()));
        // Written on, it goes along.
        drafts.follow("local", "/work/lumen", Draft::default);
        assert_eq!(drafts.follow("local", "/work/orbit", || words("Count the frames twice")), None);
        assert_eq!((next("/work/lumen"), next("/work/orbit")), (String::new(), "Count the frames twice".into()));
    }

    /// What a project's pencil in the list goes by: nothing on the page itself
    /// waits, and what was left by a window of before does until it is taken
    /// up.
    #[test]
    fn something_waits_for_a_project_until_it_is_on_the_page_or_was_started() {
        let _home = Home::new("waits");
        let mut before = Drafts::default();
        for (computer, key) in [("local", "/work/orbit"), ("studio", "none:/Users/ada/notes")] {
            before.open(computer, key);
            before.close(words("Sort them"));
        }
        let mut drafts = Drafts::default();
        assert!(drafts.waits("local", "/work/orbit") && drafts.waits("studio", ""), "the window of before left them");
        assert!(!drafts.waits("studio", "/work/orbit") && !drafts.waits("local", "") && !drafts.waits("local", "/work/atlas"));
        for (computer, key, root) in [("local", "/work/orbit", "/work/orbit"), ("studio", "none:/Users/ada/notes", "")] {
            assert_eq!(drafts.open(computer, key).words, "Sort them");
            assert!(!drafts.waits(computer, root), "it is on the page");
            drafts.close(words("Sort them by day"));
            assert!(drafts.waits(computer, root));
            // A picture alone waits as well.
            drafts.open(computer, key);
            drafts.close(Draft { files: vec!["/tmp/a.png".into()], ..Draft::default() });
            assert!(drafts.waits(computer, root));
            drafts.open(computer, key);
            drafts.sent();
            drafts.going(vec![]);
            assert!(!drafts.waits(computer, root), "it was started");
        }
        // Gone to another window it waits there.
        let mut own = Drafts::default();
        let mut main = Drafts::default();
        before.open("local", "/work/lumen");
        before.close(words("Count the frames"));
        assert!(main.waits("local", "/work/lumen"));
        main.open("local", "/work/lumen");
        main.close(words("Count the frames"));
        own.join(main.part(|of| of.1 == "/work/lumen"), None);
        assert!(own.waits("local", "/work/lumen") && !main.waits("local", "/work/lumen"));
    }

    #[test]
    fn the_one_draft_of_a_window_of_before_goes_to_the_first_page_and_is_read_once() {
        let _home = Home::new("before");
        let before = file_before().unwrap();
        kept::put(&before, b"Written for any project").unwrap();
        let mut drafts = Drafts::default();
        assert_eq!(drafts.open("local", "/work/orbit").words, "Written for any project");
        assert_eq!(kept::read(&before), Ok(None), "its file goes once the project's own has the words");
        assert_eq!((next("/work/orbit"), next("/work/atlas")), ("Written for any project".into(), String::new()));
    }

    /// The window keeps the words with every letter, and stands still for as
    /// long as that takes.
    #[test]
    fn the_page_is_written_on_while_the_disk_takes_nothing() {
        let home = Home::new("still");
        let on_disk = |root: &str| kept_words(root).is_file();
        let mut drafts = Drafts::default();
        drafts.open("local", "/work/orbit");
        drafts.keep("Fix");
        kept::settle();
        assert!(on_disk("/work/orbit"));
        let disk = kept::stands::still(&home.0);
        for typed in ["Fix the", "Fix the scroll"] {
            drafts.keep(typed);
        }
        assert_eq!(next("/work/orbit"), "Fix the scroll");
        assert_eq!(drafts.follow("local", "/work/atlas", || words("Fix the scroll")), None);
        assert_eq!((next("/work/orbit"), next("/work/atlas")), (String::new(), "Fix the scroll".into()));
        assert_eq!((on_disk("/work/orbit"), on_disk("/work/atlas")), (true, false));
        drop(disk);
        kept::settle();
        assert_eq!((on_disk("/work/orbit"), on_disk("/work/atlas")), (false, true));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_said_and_never_written_over() {
        let _home = Home::new("unread");
        let file = file_of(&("local".into(), "/work/orbit".into())).unwrap();
        // A byte that is no text costs itself.
        kept::put(&file, b"Half \xff a word").unwrap();
        assert_eq!(next("/work/orbit"), "Half \u{fffd} a word");
        // A folder stands in its place.
        kept::put(&file, b"").unwrap();
        std::fs::create_dir(&file).unwrap();
        let mut drafts = Drafts::default();
        assert_eq!(drafts.open("local", "/work/orbit"), Draft::default());
        let said = drafts.says().unwrap();
        assert!(said.1 && said.0.starts_with("The words written here last time could not be read (") && said.0.ends_with("): what you write now is not kept until they can be."), "{said:?}");
        drafts.keep("New words");
        // Words that go there are kept where they were written.
        drafts.close(words("New words"));
        drafts.open("local", "/work/atlas");
        drafts.keep("Write the guide");
        assert_eq!(drafts.follow("local", "/work/orbit", || words("Write the guide")), None);
        assert!(file.is_dir() && next("/work/atlas") == "Write the guide");
        // Read again with the next page there, under what was written since.
        drafts.close(words("Write the guide"));
        std::fs::remove_dir(&file).unwrap();
        kept::put(&file, b"Half a word").unwrap();
        assert_eq!(drafts.open("local", "/work/orbit").words, "Write the guide");
        assert!(earlier(&drafts));
        let mut window = Drafts::default();
        for said in ["Write the guide", "New words", "Half a word"] {
            assert_eq!(window.open("local", "/work/orbit").words, said);
            window.sent();
            window.going(vec![]);
        }
        assert_eq!(next("/work/atlas"), "", "they went on to a file that has them");
    }

    /// A page that stays open does not wait for the next one to open: what it
    /// says is so for as long as it is so.
    #[test]
    fn that_the_words_are_not_kept_is_said_as_long_as_they_are_not() {
        let home = Home::new("failing");
        let file = file_of(&("local".into(), "/work/orbit".into())).unwrap();
        let (folder, away) = (file.parent().unwrap().to_owned(), home.0.join("away"));
        let mut drafts = Drafts::default();
        drafts.open("local", "/work/orbit");
        std::fs::create_dir_all(&home.0).unwrap();
        std::fs::write(&folder, "the disk takes no drafts").unwrap();
        drafts.keep("unfinished");
        kept::settle();
        let said = drafts.says().unwrap();
        assert!(said.1 && said.0.starts_with("These words can’t be kept in case Moonship quits (") && !said.0.contains("os error"), "{said:?}");
        // With nothing typed there is nothing to keep.
        drafts.keep("");
        kept::settle();
        assert_eq!(drafts.says(), None);
        drafts.keep("unfinished");
        std::fs::remove_file(&folder).unwrap();
        kept::settle();
        assert!(drafts.says().is_none() && next("/work/orbit") == "unfinished");
        // The same of a file that cannot be read: under the page, without its
        // being opened anew.
        std::fs::rename(&file, &away).unwrap();
        std::fs::create_dir(&file).unwrap();
        let mut drafts = Drafts::default();
        drafts.open("local", "/work/orbit");
        drafts.keep("Written since");
        assert!(drafts.says().is_some_and(|(_, wrong)| wrong) && drafts.read_again().is_some_and(|left| left <= kept::ASKED_AGAIN));
        std::fs::remove_dir(&file).unwrap();
        std::fs::rename(&away, &file).unwrap();
        drafts.shelves.values_mut().for_each(|shelf| shelf.unread.as_mut().unwrap().1 -= kept::ASKED_AGAIN);
        assert!(drafts.read_again().is_none() && earlier(&drafts));
        assert_eq!(next("/work/orbit"), "Written since");
        drafts.sent();
        drafts.going(vec![]);
        assert_eq!(next("/work/orbit"), "unfinished");
    }

    /// What is typed goes to another project, where something was written
    /// before: wherever the program ends, no word of the two is gone.
    #[test]
    fn words_are_in_a_file_wherever_the_writing_of_them_ends() {
        let of = |root: &str| file_of(&("local".into(), root.into()));
        let texts = || ["/work/orbit", "/work/atlas"].map(|root| words_of(of(root).as_deref()).unwrap());
        crate::alone::at_every_step(
            |dir| kept::as_in(&dir.join("state"), || kept::put(&of("/work/atlas").unwrap(), b"Write the guide").unwrap()),
            |_| {
                let settles = || (0..2).for_each(|_| kept::settle());
                let mut drafts = Drafts::default();
                drafts.open("local", "/work/orbit");
                drafts.keep("Fix the scroll");
                settles();
                drafts.follow("local", "/work/atlas", || words("Fix the scroll"));
                drafts.keep("Fix the scroll");
                settles();
            },
            |_, how| {
                let (all, typed) = (texts().concat(), "Fix the scroll");
                assert!(all.contains("Write the guide"), "{how}: {:?}", texts());
                // It is in none in the four steps of its own first writing.
                let first = how.strip_suffix(" end").is_some_and(|step| step.parse::<u32>().unwrap() <= 4);
                assert!(first || all.contains(typed), "{how}: {:?}", texts());
                let mut next = Drafts::default();
                next.open("local", "/work/atlas");
                next.keep("And again");
                kept::settle();
                assert!(texts()[1].contains("And again"), "{how}");
            },
        );
    }

    #[test]
    fn work_that_could_not_be_made_comes_back_over_what_was_written_since() {
        let _home = Home::new("again");
        let mut drafts = Drafts::default();
        let orbit = || ("local".to_owned(), "/work/orbit".to_owned());
        drafts.open("local", "/work/orbit");
        drafts.keep("Fix the scroll");
        drafts.sent();
        drafts.open("local", "/work/orbit");
        drafts.keep("Then the wheel");
        drafts.close(words("Then the wheel"));
        // A window that ends before the first is made has both.
        assert_eq!(next("/work/orbit"), "Then the wheel");
        drafts.going(vec![(orbit(), "Fix the scroll".into())]);
        drafts.again("local", "/work/orbit", "Fix the scroll");
        drafts.going(vec![]);
        assert!(earlier(&drafts));
        assert_eq!(next("/work/orbit"), "Fix the scroll");
        // Left, it is there the next time, and so is the other after it.
        drafts.close(words("Fix the scroll"));
        assert_eq!(drafts.open("local", "/work/orbit").words, "Fix the scroll");
        drafts.keep("");
        drafts.close(Draft::default());
        assert_eq!(drafts.open("local", "/work/orbit").words, "Then the wheel");
    }

    /// A project of another computer is one of the same list: what is written
    /// goes along to it as to any other, and what the folder of work without
    /// a project has of its own waits under it.
    #[test]
    fn what_was_written_goes_along_to_another_computer_and_back_and_work_without_a_project_is_found_again() {
        let _home = Home::new("carried");
        let mut drafts = Drafts::default();
        drafts.open("local", "/work/orbit");
        drafts.keep("Fix the scroll");
        let (_, id) = drafts.on_page().unwrap();
        assert!(drafts.follow("studio", "/srv/ingest", || words("Fix the scroll")).is_none(), "the page keeps what it says");
        assert_eq!((drafts.on_page(), next("/work/orbit")), (Some((("studio".into(), "/srv/ingest".into()), id)), String::new()));
        drafts.close(words("Fix the scroll"));
        assert_eq!(drafts.open("local", "/work/orbit"), Draft::default());
        drafts.close(Draft::default());
        assert_eq!(drafts.open("studio", "/srv/ingest").words, "Fix the scroll");
        // Without a project the folder of the last one left is the next
        // one's, also after the window was closed.
        assert_eq!(drafts.loose_left("local"), None);
        drafts.close(Draft::default());
        drafts.open("local", "none:/work/notes");
        drafts.close(words("Sort these"));
        drafts.open("local", "none:/work/atlas");
        drafts.close(Draft::default());
        assert_eq!((drafts.loose_left("local").as_deref(), drafts.loose_left("studio")), (Some("/work/notes"), None));
        kept::settle();
        assert_eq!(Drafts::default().loose_left("local").as_deref(), Some("/work/notes"));
    }

    /// Said on the page, and somewhere else looked at before the words came:
    /// they are in its draft, on the disk too, and it is that one still where
    /// one comes back to it, with nothing written there as well.
    #[test]
    fn what_was_said_on_a_page_that_was_put_away_is_in_its_draft() {
        let _home = Home::new("said");
        let of = ("local".to_owned(), "/work/orbit".to_owned());
        let mut drafts = Drafts::default();
        drafts.open(&of.0, &of.1);
        let (_, id) = drafts.on_page().unwrap();
        drafts.close(words("Fix the login"));
        drafts.add_words((of.clone(), id), "and test it.");
        kept::settle();
        assert_eq!(waiting(&of.0, &of.1), ["Fix the login and test it."]);
        assert_eq!((drafts.open(&of.0, &of.1).words.as_str(), drafts.on_page().unwrap().1), ("Fix the login and test it.", id));
        // With nothing written yet.
        let notes = ("local".to_owned(), "/work/notes".to_owned());
        drafts.follow(&notes.0, &notes.1, Draft::default);
        let mut drafts = Drafts::default();
        drafts.open(&notes.0, &notes.1);
        let (_, id) = drafts.on_page().unwrap();
        drafts.close(Draft::default());
        drafts.open(&notes.0, &notes.1);
        assert_eq!(drafts.on_page().unwrap().1, id, "come back to, it is the draft one talks to");
        drafts.close(Draft::default());
        drafts.add_words((notes.clone(), id), "Sort them.");
        assert_eq!((drafts.open(&notes.0, &notes.1).words.as_str(), drafts.on_page().unwrap().1), ("Sort them.", id));
    }

    #[test]
    fn files_that_come_late_are_with_the_words_they_were_asked_for() {
        let _home = Home::new("files");
        let mut drafts = Drafts::default();
        drafts.open("local", "/work/orbit");
        let asked = drafts.on_page().unwrap();
        drafts.close(words("Fix the scroll"));
        drafts.open("local", "/work/atlas");
        let empty = drafts.on_page().unwrap();
        drafts.close(Draft::default());
        // A folder is named in them.
        let folder = std::env::temp_dir().display().to_string();
        drafts.add_files(asked, &["/tmp/a.png".into(), folder.clone()]);
        drafts.add_files(empty, &["/tmp/b.png".into()]);
        let there = drafts.open("local", "/work/orbit");
        assert_eq!((there.files.as_slice(), there.words.trim_end()), (["/tmp/a.png".to_owned()].as_slice(), format!("Fix the scroll @{folder}").as_str()));
        drafts.close(Draft::default());
        assert_eq!(drafts.open("local", "/work/atlas").files, ["/tmp/b.png"]);
    }
}
