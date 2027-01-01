//! The tree of the folder of the Terminal in front, beside the live panes.
//! It lists what that computer's Core tells, opens a file through the
//! editor's own checks, and since 0.29 makes, renames, moves, duplicates
//! and puts in the trash through the same Core: never a path read here as
//! if it were this computer's. Of a workspace with several repositories it
//! is one tree, each of them a folder at its top.
mod filter;
mod manage;
mod menu;
mod roots;
mod status;
use super::*;
use self::roots::{Reading, Root};
use crate::app::card::{self, Paint, tint};
use crate::app::icons::Icon;
use crate::app::sidebar::list::cut_middle;
use crate::app::text_field::visible;
use crate::review::files::{self, Act, Answer, Call, Catalog, Issue, Kind};
use std::{
    borrow::Cow,
    collections::{BTreeSet, HashSet},
    fmt::Write as _,
    time::{Duration, Instant},
};

/// How often the tree in sight is listed again by itself, at the most:
/// a project whose listing costs more is listed less often, so that this
/// takes no more than a fiftieth of what one core can do.
const AGAIN: Duration = Duration::from_secs(4);
const SHARE: u32 = 50;
/// While the agent writes, a share of the time again, every other second
/// at the most.
const WRITING_SHARE: u32 = 20;
const WRITING: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(600);

/// A branch's sign before its name in the head, and the least of a long name
/// that can be read.
const SIGN: f64 = 14.;
const READ: f64 = 72.;

#[derive(Clone)]
struct Source {
    computer: Connection,
    at: sidebar::Stand,
    branch: Option<String>,
}
impl Source {
    fn same_folder(&self, computer: &Connection, folder: &str) -> bool {
        computer.same(&self.computer) && self.at.folder == folder
    }

    fn current(&self, computer: &Connection, bar: &Bar) -> bool {
        computer.same(&self.computer)
            && !computer.retired()
            && !computer.stale()
            && self
                .branch
                .as_deref()
                .is_none_or(|name| bar.branch_in_front() == Some(name))
            && bar.tree_in_front().as_ref() == Some(&self.at)
    }

    /// Whether what was asked of it is an answer for `now`: the same place, on
    /// the same branch as far as that was known. A workspace's own is the same
    /// beside any Terminal.
    fn is_now(&self, now: &Source) -> bool {
        self.same_folder(&now.computer, &now.at.folder)
            && self.at.workspace == now.at.workspace
            && (self.at.workspace.is_some() || self.at.terminal == now.at.terminal)
            && (self.branch.is_none() || self.branch == now.branch)
    }
}

// Retain just disclosure and scroll positions for recently viewed
// folders. A directory is always read again after leaving the project.
struct Position {
    source: Source,
    expanded: HashSet<String>,
    offset: f64,
}

/// What goes to another window: the tree as it stands, with what is chosen
/// in it, looked for or being named, and where one was in other folders.
pub(super) struct Part {
    tree: Option<Box<Explorer>>,
    recent: VecDeque<Position>,
}

#[derive(Default)]
pub(super) struct Explorer {
    source: Option<Source>,
    /// The folders whose files it shows: the source's own, or each of its
    /// repositories where it has several, as the list told them.
    roots: Vec<Root>,
    told: Vec<crate::app::projects::Repository>,
    /// What is still being read of folders the tree has left.
    left: Vec<Reading>,
    recent: VecDeque<Position>,
    filter: Option<filter::Filter>,
    menu: Option<menu::Target>,
    /// The tab, and its file, revealed last: a tab showing another file,
    /// as a picture flipped to the next, is revealed again.
    revealed: Option<(u64, String)>,
    /// The one a repository was opened for, to reveal it once that is read.
    opened_for: Option<(u64, String)>,
    /// The Terminal without a project whose folder was opened in the tree,
    /// and that folder: once, so that closing it by hand holds.
    loose_shown: Option<(u32, String)>,
    expanded: HashSet<String>,
    rows: Vec<Row>,
    offset: f64,
    hover: Option<Action>,
    pressed: Option<Action>,
    /// Whether the pointer is over the panel, whichever side of it shows.
    pointed: bool,
    /// How often the workspace was looked at when the letters were read.
    looks: u64,
    /// Names that start with a dot are listed.
    hidden: bool,
    /// When it is woken to list again, and whether the window was in front.
    waking: Option<Instant>,
    front: bool,
    /// The paths chosen, the one the keys move from, and the one a range
    /// with Shift goes from.
    selected: BTreeSet<String>,
    cursor: Option<String>,
    anchor: Option<String>,
    /// The tree has the keys.
    pub(super) focused: bool,
    manage: manage::Manage,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Find,
    /// The head's "…": new files and folders, and the tree's own choices.
    More,
    /// Try Again, where the folder could not be read: the read again that
    /// Refresh in "…" gives once there is a folder to show.
    Again,
    Row(usize),
    /// The bar under the tree: its Undo, and the rest of it.
    Undo,
    Told,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    /// Its path in the tree: in a repository of several it begins with the id
    /// of that, which is the path of the repository itself.
    path: String,
    /// Which of the tree's folders it is in.
    root: usize,
    depth: usize,
    folder: bool,
    /// What it holds is listed only when it is opened.
    lazy: bool,
    ignored: bool,
}

/// What a path ends in.
fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The folder a path is in, or "" at the top.
fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The rows of the folder `prefix` (empty, or ending in "/"), with those of
/// the folders opened in it. Catalog paths are sorted: a directory owns a
/// contiguous run, including when a file such as "app.rs" sits next to
/// "app/". `prefix` and those are paths in the root `at`; its repositories
/// that stand at the top of the tree are left out of its folders.
fn expand(tree: &Explorer, at: usize, catalog: &Catalog, prefix: &str, depth: usize, ignored: bool, rows: &mut Vec<Row>) {
    let root = &tree.roots[at];
    let row = |path: &str, folder: bool, lazy: bool, ignored: bool| Row { path: root.path(path), root: at, depth, folder, lazy, ignored };
    let start = prefix.len();
    let paths = &catalog.paths;
    let first = paths.partition_point(|p| p.as_str() < prefix);
    let mut dirs: Vec<Row> = vec![];
    let mut leaves: Vec<Row> = vec![];
    let mut names = HashSet::new();
    let mut i = first;
    while let Some(path) = paths.get(i).filter(|path| path.starts_with(prefix)) {
        let Some(relative) = path.get(start..).and_then(|rest| rest.find('/')) else {
            leaves.push(row(path, false, false, ignored));
            i += 1;
            continue;
        };
        let end = start + relative;
        let dir = &path[..end];
        names.insert(dir.to_owned());
        dirs.push(row(dir, true, false, ignored));
        let sub = &path[..=end];
        i += paths[i..].partition_point(|p| p.starts_with(sub));
    }
    let first = catalog.lazy.partition_point(|l| l.path.as_str() < prefix);
    for lazy in catalog.lazy[first..].iter().take_while(|l| l.path.starts_with(prefix)) {
        if lazy.path[start..].contains('/') || root.has_inside(&lazy.path) || !names.insert(lazy.path.clone()) {
            continue;
        }
        let row = row(&lazy.path, lazy.folder, lazy.folder, ignored || lazy.ignored);
        if lazy.folder { dirs.push(row) } else { leaves.push(row) }
    }
    if let Some(held) = root.folders.get(prefix.trim_end_matches('/')) {
        for (name, kind) in held {
            let path = format!("{prefix}{name}");
            if root.has_inside(&path) || !names.insert(path.clone()) || paths.binary_search(&path).is_ok() {
                continue;
            }
            let folder = *kind == Kind::Folder;
            let row = row(&path, folder, folder, ignored);
            if folder { dirs.push(row) } else { leaves.push(row) }
        }
    }
    let order = |a: &Row, b: &Row| status::natural(last(&a.path), last(&b.path));
    dirs.sort_unstable_by(order);
    leaves.sort_unstable_by(order);
    for dir in dirs {
        let show = tree.expanded.contains(&dir.path);
        let (sub, ignored) = (format!("{}/", root.inner(&dir.path).unwrap_or_default()), dir.ignored);
        rows.push(dir);
        if show {
            expand(tree, at, catalog, &sub, depth + 1, ignored, rows);
        }
    }
    rows.extend(leaves);
}

impl Explorer {
    /// Whether its search has the keyboard, as it does while it is open.
    pub(super) fn searching(&self) -> bool {
        self.filter.is_some()
    }

    /// What the tree has read of the folder files are read in at a place.
    pub(super) fn catalog(&self, computer: &Connection, bar: &Bar, at: &sidebar::Stand) -> Option<Arc<Catalog>> {
        let source = self.source.as_ref().filter(|source| source.current(computer, bar))?;
        let root = match self.alone() {
            Some(root) => (source.at == *at).then_some(root),
            // A Terminal below its top can be in a repository of its own.
            None => self.roots.iter().find(|root| root.source.at.folder == at.folder && !root.stale),
        };
        root?.catalog.clone()
    }

    fn rebuild(&mut self) {
        let before = |action: Option<Action>| match action {
            Some(Action::Row(at)) => self.rows.get(at).map(|row| (at, row.path.clone())),
            _ => None,
        };
        let (pressed, hover) = (before(self.pressed), before(self.hover));
        let mut rows = vec![];
        for (at, root) in self.roots.iter().enumerate() {
            let depth = usize::from(!root.id.is_empty());
            if depth > 0 {
                rows.push(Row { path: root.id.clone(), root: at, depth: 0, folder: true, lazy: false, ignored: root.missing });
            }
            if let Some(catalog) = root.catalog.as_ref().filter(|_| self.opened(root)) {
                expand(self, at, catalog, "", depth, false, &mut rows);
            }
        }
        let own = self.roots.iter().position(|root| root.id.is_empty()).unwrap_or_default();
        self.rows = rows;
        self.manage.place(&mut self.rows, own);
        // A press goes on where its row is still what it was.
        let stays = |was: Option<(usize, String)>| was.filter(|(at, path)| self.rows.get(*at).is_some_and(|row| row.path == *path)).map(|(at, _)| Action::Row(at));
        (self.pressed, self.hover) = (stays(pressed), stays(hover));
    }

    /// The same as something came in by itself: what is in sight stays where
    /// it is, whatever comes above it.
    fn rebuild_in_place(&mut self) {
        let top = self.offset.round();
        let first = self.rows.get(top as usize).filter(|_| top > 0.).map(|row| row.path.clone());
        self.rebuild();
        if let Some(at) = first.and_then(|path| self.rows.iter().position(|row| row.path == path)) {
            self.offset += at as f64 - top;
        }
    }

    /// The path in its folder of a row.
    fn inner<'a>(&'a self, row: &'a Row) -> &'a str {
        self.roots.get(row.root).and_then(|root| root.inner(&row.path)).unwrap_or_default()
    }

    /// The repository a row is itself, where it is one.
    fn head(&self, row: &Row) -> Option<&Root> {
        self.roots.get(row.root).filter(|root| !root.id.is_empty() && root.id == row.path)
    }

    /// What a row says.
    fn label<'a>(&'a self, row: &'a Row) -> &'a str {
        self.head(row).map_or_else(|| last(&row.path), |root| &root.name)
    }

    /// How a file differs from the last commit.
    fn badge(&self, row: &Row) -> Option<&status::Badge> {
        self.roots.get(row.root)?.badges.get(self.inner(row))
    }

    /// The id a file of one of several repositories is opened and reviewed by:
    /// that of the repository, or of the workspace for what stands beside them.
    fn id_of(&self, at: usize) -> Option<&str> {
        if !self.several() {
            return None;
        }
        self.roots.get(at).map(|root| root.id.as_str()).filter(|id| !id.is_empty()).or(self.source.as_ref()?.at.workspace.as_deref())
    }

    /// Without a project in a folder inside a repository: the tree is the
    /// repository's, as for every Terminal there, and opens at that folder,
    /// once for each time its Terminal comes in front.
    fn show_loose_folder(&mut self, view: View, temp: Option<(u32, &str)>, panel: Rect, scale: f64) -> bool {
        let Some((terminal, folder)) = temp else {
            self.loose_shown = None;
            return false;
        };
        let (Some(catalog), Some(source)) = (self.alone().and_then(|root| root.catalog.as_ref()), &self.source) else { return false };
        if source.at.terminal != terminal || self.pressed.is_some() || self.menu.is_some() || self.filter.is_some() || self.manage.busy() {
            return false;
        }
        let Some(inside) = Path::new(folder).strip_prefix(&catalog.root).ok().and_then(Path::to_str).filter(|inside| !inside.is_empty()) else { return false };
        let shown = (terminal, inside.to_owned());
        if self.loose_shown.as_ref() == Some(&shown) {
            return false;
        }
        let inside = shown.1.clone();
        self.loose_shown = Some(shown);
        self.reveal(&Layout::new(panel, scale, self), &inside);
        let Some(at) = self.rows.iter().position(|row| row.folder && row.path == inside) else { return true };
        if !self.expanded.contains(&inside) {
            self.toggle(view, &inside, Some(true));
        }
        // The folder at the top, with what it holds under it.
        self.hover = None;
        self.offset = at as f64;
        true
    }

    /// Where a file that is read in `folder` is in the tree.
    pub(super) fn path_of(&self, folder: &str, path: &str) -> Option<String> {
        if self.alone().is_some() {
            return Some(path.to_owned());
        }
        Some(self.roots.get(self.root_for(folder)?)?.path(path))
    }

    /// Reveal a document opened from a diff, search result or another tab
    /// once. Later typing must respect a manual collapse or scroll.
    fn follow_document(&mut self, file: &crate::app::files::Files, panel: Rect, scale: f64) -> bool {
        let Some(path) = file.path() else { return false };
        if self.revealed.as_ref().is_some_and(|(tab, told)| *tab == file.tab && told == path)
            || self.pressed.is_some()
            || self.menu.is_some()
            || self.filter.is_some()
            || self.manage.busy()
            || !self.source.as_ref().is_some_and(|s| file.connection.same(&s.computer))
        {
            return false;
        }
        let Some(root) = self.root_for(&file.folder).map(|at| &self.roots[at]) else { return false };
        let key = Some((file.tab, path.to_owned()));
        if root.catalog.is_none() {
            // Its repository opens for it, once, and is read.
            if self.opened(root) || root.missing || root.error.is_some() || self.opened_for == key {
                return false;
            }
            let id = root.id.clone();
            self.expanded.insert(id);
            self.opened_for = key;
            self.rebuild();
            return true;
        }
        let path = root.path(path);
        self.revealed = key;
        self.reveal(&Layout::new(panel, scale, self), &path);
        if self.rows.iter().any(|r| r.path == path) && !self.focused {
            self.select_only(&path);
        }
        true
    }

    fn select_only(&mut self, path: &str) {
        self.selected.clear();
        self.selected.insert(path.to_owned());
        self.cursor = Some(path.to_owned());
        self.anchor = Some(path.to_owned());
    }

    /// The roots whose files show, by their places: what is folded is not
    /// read.
    fn open_roots(&self) -> Vec<usize> {
        (0..self.roots.len()).filter(|&at| self.opened(&self.roots[at])).collect()
    }

    /// Lists again all that shows.
    fn load(&mut self, waker: Waker, quiet: bool) {
        for at in self.open_roots() {
            if self.roots[at].pending.is_none() && !self.roots[at].missing {
                self.roots[at].load(waker.clone(), self.hidden, quiet, None);
            }
        }
    }

    /// Asks what a folder of the tree the list does not go into holds.
    fn list_folder(&mut self, waker: Waker, path: &str) {
        let Some((at, inner)) = self.within(path) else { return };
        let hidden = self.hidden;
        self.roots[at].list_folder(waker, hidden, inner);
    }

    /// The panel looked at the workspace again, `looks` times by now.
    pub(super) fn follow(&mut self, view: View, computer: &Connection, folder: &str, looks: u64) {
        let same = std::mem::replace(&mut self.looks, looks) == looks;
        if same || !self.source.as_ref().is_some_and(|s| s.same_folder(computer, folder)) {
            return;
        }
        for at in self.open_roots() {
            self.refresh(view, at);
        }
    }

    // A successful save changes Git status even when every file name
    // remains the same. Keep the visible tree, filter and expansion.
    pub(super) fn refresh_changes(&mut self, view: View, computer: &Connection, folder: &str) {
        if self.source.as_ref().is_some_and(|s| computer.same(&s.computer))
            && let Some(at) = self.root_for(folder)
        {
            self.refresh(view, at);
        }
    }

    fn refresh(&mut self, view: View, at: usize) {
        let wait = self.cost().saturating_mul(WRITING_SHARE).clamp(WRITING, LONGEST);
        let root = &mut self.roots[at];
        if root.pending.is_some() {
            return;
        }
        // A file the agent wrote, or one it took away, shows: the list is
        // asked for again, at most every other second, and less often as
        // a listing costs more.
        if root.catalog.is_some() && root.listed.is_none_or(|at| at.elapsed() >= wait) {
            self.fresh(view, at);
            return;
        }
        root.read_letters(view.waker());
    }

    /// What listing all that shows cost last.
    fn cost(&self) -> Duration {
        self.roots.iter().filter(|root| self.opened(root)).map(|root| root.cost).sum()
    }

    /// Lists again what shows, as it may have changed, once in a while:
    /// as often as what the last listing cost allows, and over a link
    /// nothing comes back while what the tree shows is as it was; the
    /// folders open that the listing does not go into, too.
    fn again(&mut self, view: View) {
        let wait = self.cost().saturating_mul(SHARE).clamp(AGAIN, LONGEST);
        let (now, busy, hidden) = (Instant::now(), self.manage.busy(), self.hidden);
        let mut next: Option<Instant> = None;
        for at in self.open_roots() {
            let root = &mut self.roots[at];
            let due = root.listed.map(|at| at + wait);
            if root.pending.is_none() && root.catalog.is_some() && !busy && due.is_none_or(|due| now >= due) {
                let stamp = root.stamp;
                root.load(view.waker(), hidden, true, stamp);
                self.list_open(view, at);
            } else if let Some(due) = due {
                next = Some(next.map_or(due, |next| next.min(due)));
            }
        }
        // Woken once for when it is due.
        if let Some(due) = next.filter(|due| self.waking != Some(*due)) {
            self.waking = Some(due);
            view.waker().wake_after(due.saturating_duration_since(now) + Duration::from_millis(20));
        }
    }

    /// Lists a root whole, and the folders open in it that this does not go
    /// into: the window came to the front, or the agent wrote.
    fn fresh(&mut self, view: View, at: usize) {
        let (busy, hidden) = (self.manage.busy(), self.hidden);
        let root = &mut self.roots[at];
        if root.pending.is_some() || root.catalog.is_none() || busy {
            return;
        }
        root.load(view.waker(), hidden, true, None);
        self.list_open(view, at);
    }

    /// The folders open in a root that a listing does not go into, listed
    /// again.
    fn list_open(&mut self, view: View, at: usize) {
        let root = &self.roots[at];
        let open: Vec<String> = root.folders.keys().filter(|p| p.is_empty() || self.expanded.contains(&root.path(p))).cloned().collect();
        let hidden = self.hidden;
        let root = &mut self.roots[at];
        root.folders.retain(|p, _| open.contains(p));
        for path in open {
            root.list_folder(view.waker(), hidden, &path);
        }
    }

    /// The window came to the front: what shows is listed again.
    fn in_front(&mut self, view: View, key: bool) {
        if key && !std::mem::replace(&mut self.front, key) {
            for at in self.open_roots() {
                self.fresh(view, at);
            }
        }
        self.front = key;
    }

    fn clear_details(&mut self) {
        self.filter = None;
        self.menu = None;
    }
    /// Nothing is under the pointer here any more.
    pub(super) fn forget_pointer(&mut self) {
        self.hover = None;
    }

    /// Takes out what is of the folders that go to another window.
    pub(super) fn part(&mut self, computer: &Connection, goes: &sidebar::Goes) -> Part {
        let of = |source: &Source| source.computer.same(computer) && goes.stands(&source.at);
        let recent = documents::taken(&mut self.recent, |position| of(&position.source));
        let tree = self.source.as_ref().is_some_and(of).then(|| {
            self.let_go();
            let mut tree = Explorer { hidden: self.hidden, ..Explorer::default() };
            self.exchange(&mut tree);
            Box::new(tree)
        });
        Part { tree, recent }
    }

    /// Puts it in: the tree stands `here` as it did, or opens as it was left
    /// once one comes back to its folder.
    pub(super) fn join(&mut self, part: Part, here: bool) {
        let Part { tree, mut recent } = part;
        if let Some(mut tree) = tree {
            if here {
                self.leave();
                self.exchange(&mut tree);
            } else {
                tree.leave();
                recent.extend(tree.recent);
            }
        }
        self.recent.retain(|own| !recent.iter().any(|position| position.source.same_folder(&own.source.computer, &own.source.at.folder)));
        recent.append(&mut self.recent);
        self.recent = recent;
        self.recent.truncate(16);
    }

    /// Changes the tree with another window's. What is of the window stays:
    /// where one was in other folders, the pointer, and whether it is in
    /// front.
    fn exchange(&mut self, other: &mut Explorer) {
        std::mem::swap(self, other);
        std::mem::swap(&mut self.recent, &mut other.recent);
        std::mem::swap(&mut self.pointed, &mut other.pointed);
        std::mem::swap(&mut self.looks, &mut other.looks);
        std::mem::swap(&mut self.front, &mut other.front);
    }

    /// The tree goes to another window: the pointer lets go of it, and what
    /// wakes this one for it is asked for anew there.
    fn let_go(&mut self) {
        (self.hover, self.pressed, self.menu, self.waking) = (None, None, None, None);
        self.manage.release();
        self.filter = self.filter.take().map(filter::Filter::anew);
    }

    fn leave(&mut self) {
        self.clear_details();
        (self.revealed, self.opened_for) = (None, None);
        self.focused = false;
        if let Some(source) = self.source.take() {
            self.recent
                .retain(|p| !p.source.computer.retired() && !p.source.computer.stale());
            // Of several repositories also that none is open.
            let kept = !self.expanded.is_empty() || self.offset > 0. || self.several();
            if !source.computer.retired() && !source.computer.stale() && kept {
                self.recent.push_front(Position {
                    source,
                    expanded: std::mem::take(&mut self.expanded),
                    offset: self.offset,
                });
                self.recent.truncate(16);
            }
            self.expanded.clear();
            self.offset = 0.;
            self.left.extend(self.roots.drain(..).filter_map(|root| root.pending));
            self.told.clear();
            self.rows = vec![];
            self.hover = None;
            self.pressed = None;
            self.selected.clear();
            self.cursor = None;
            self.anchor = None;
            self.manage = manage::Manage::default();
        }
    }

    /// Has the tree be of what is in front. Of several repositories the one
    /// `chosen` in Changes is open at first, or that the Terminal works in.
    pub(super) fn sync(&mut self, bar: &Bar, computer: &Connection, chosen: Option<&str>, view: View) {
        if computer.retired() || computer.stale() {
            self.leave();
            self.left.clear();
            return;
        }
        let Some(at) = bar.tree_in_front() else {
            self.leave();
            return;
        };
        let repositories = bar.repositories_at(&at);
        // Each of several is on a branch of its own.
        let branch = bar.branch_in_front().filter(|_| repositories.is_empty()).map(str::to_owned);
        if let Some(source) = &mut self.source
            && source.same_folder(computer, &at.folder)
        {
            source.branch = branch;
            if source.at != at {
                // File operations still carry the new terminal, the live
                // directory and the host's project and revision keys.
                source.at = at;
                self.filter = None;
                self.menu = None;
                self.hover = None;
                self.pressed = None;
                for root in &mut self.roots {
                    root.error = None;
                }
            }
        } else {
            self.leave();
            // A project that had one repository then has others open.
            let was = |p: &Position| p.source.same_folder(computer, &at.folder) && (repositories.is_empty() || p.source.at.workspace == at.workspace);
            if let Some(pos) = self.recent.iter().position(was).and_then(|i| self.recent.remove(i)) {
                self.expanded = pos.expanded;
                self.offset = pos.offset;
            } else if !repositories.is_empty() {
                let folders = bar.folders_of(at.terminal);
                let one = |id: &str| repositories.iter().find(|one| one.id == id && !one.missing);
                let here = || folders.first().and_then(|(one, _)| *one).and_then(|works_in| one(&works_in.id));
                let first = chosen.and_then(one).or_else(here).or_else(|| repositories.iter().find(|one| !one.missing));
                self.expanded.extend(first.map(|one| one.id.clone()));
            }
            self.source = Some(Source { computer: computer.clone(), at, branch });
        }
        if let Some(source) = self.source.clone() {
            self.follow_roots(&source, repositories);
        }
        // During rapid tab changes nothing else is read on this route while
        // what was asked of a folder before is on its way: its answer counts
        // for nothing, unless one came back to that.
        self.left.retain(|job| computer.same(&job.source.computer) && !job.over());
        for at in 0..self.roots.len() {
            let root = &mut self.roots[at];
            if root.pending.is_none() && root.catalog.is_none() {
                let same = self.left.iter().position(|job| job.source.is_now(&root.source));
                root.pending = same.map(|job| self.left.swap_remove(job));
            }
            if let Some((job, result)) = root.heard_list() {
                self.listed(view, at, job, result);
            }
            self.rest_came(view, at);
            let root = &mut self.roots[at];
            let late = root.late();
            if std::mem::replace(&mut root.waited, late) != late {
                view.request_frame();
            }
        }
        if self.left.is_empty() {
            for at in 0..self.roots.len() {
                let root = &self.roots[at];
                let shows = self.opened(root) || self.filter.as_ref().is_some_and(|filter| filter.looks_in(&root.id));
                let (root, hidden) = (&mut self.roots[at], self.hidden);
                if root.stale && root.pending.is_none() {
                    root.load(view.waker(), hidden, true, None);
                } else if shows && root.unread() {
                    root.load(view.waker(), hidden, false, None);
                }
            }
        }
    }

    /// Which of its repositories have something that is not committed.
    fn mark(&mut self, view: View, changed: impl Fn(&str) -> bool) {
        for root in self.roots.iter_mut().filter(|root| !root.id.is_empty()) {
            if std::mem::replace(&mut root.changed, changed(&root.id)) != root.changed {
                view.request_frame();
            }
        }
    }

    /// The letters of a root and what its folders hold, as they come in.
    fn rest_came(&mut self, view: View, at: usize) {
        let came = self.roots[at].heard();
        if came.letters {
            view.request_frame();
        }
        let mut changed = came.folders;
        // A folder that could not be read closes again and says so: the
        // next press asks for it once more. One listed before keeps what it
        // showed.
        for (path, issue) in came.unread {
            let root = &self.roots[at];
            if !root.folders.contains_key(&path) && self.expanded.remove(&root.path(&path)) {
                // A bar that offers an Undo stays for its time.
                if self.manage.told() != Some(true) {
                    self.manage.tell(why_unread(&path, issue));
                }
                changed = true;
            }
        }
        if changed {
            self.rebuild_in_place();
            view.request_frame();
        }
    }

    /// A root's list came: a quiet one changes what shows only where
    /// it differs, and keeps the place, what is open and what is chosen.
    fn listed(&mut self, view: View, at: usize, job: Reading, result: files::Result<Catalog>) {
        let several = self.several();
        let root = &mut self.roots[at];
        if let Ok(catalog) = &result {
            root.stamp = Some(catalog.stamp).filter(|s| *s != [0; 32]);
            root.key = catalog.whole.then_some(catalog.project);
        }
        let stale = std::mem::take(&mut root.stale);
        match result {
            Ok(catalog) if job.quiet => {
                let same = root.catalog.as_deref().is_some_and(|c| c.project == catalog.project && c.paths == catalog.paths && c.lazy == catalog.lazy && c.hidden == catalog.hidden);
                root.badges_pending = Some((job.source, job.status));
                if same {
                    return;
                }
                root.catalog = Some(Arc::new(catalog));
                root.error = None;
            }
            Ok(catalog) => {
                root.badges.clear();
                root.catalog = Some(Arc::new(catalog));
                root.badges_pending = Some((job.source, job.status));
                // A search opened while it was read, the first time or by
                // Refresh, goes on with what was typed, among what is there
                // now.
                self.filter = self.filter.take().map(filter::Filter::anew);
                if !several {
                    self.menu = None;
                }
            }
            // A list asked again by itself that did not come leaves the
            // last one in sight.
            Err(_) if job.quiet && root.catalog.is_some() && !stale => return,
            Err(issue) => {
                root.forget();
                root.error = Some(issue);
                if several {
                    self.unread(at, issue);
                } else {
                    self.clear_details();
                }
            }
        }
        self.rebuild_in_place();
        self.keep_choice();
        self.choose_made();
        view.request_frame();
    }

    /// One of several that could not be read closes again and says so, as a
    /// folder of it does: the next press asks for it once more.
    fn unread(&mut self, at: usize, issue: Issue) {
        let root = &self.roots[at];
        let name = if root.name.is_empty() { last(&root.source.at.folder) } else { &root.name };
        let words = match issue {
            Issue::Offline => issue.unlisted().to_owned(),
            Issue::Busy | Issue::Slow | Issue::Update | Issue::ProjectSize => format!("{}: {}", visible(name), issue.unlisted()),
            issue => why_unread(name, issue),
        };
        self.expanded.remove(&root.id);
        self.filter = self.filter.take().map(filter::Filter::anew);
        if self.manage.told() != Some(true) {
            self.manage.tell(words);
        }
    }

    /// What was chosen and is no longer there is chosen no more.
    fn keep_choice(&mut self) {
        let shown: HashSet<&str> = self.rows.iter().map(|r| r.path.as_str()).collect();
        let listed = |p: &str| self.within(p).is_some_and(|(at, p)| self.roots[at].catalog.as_deref().is_some_and(|c| c.paths.binary_search_by(|x| x.as_str().cmp(p)).is_ok()));
        let known = |p: &str| shown.contains(p) || listed(p);
        let gone: Vec<String> = self.selected.iter().filter(|p| !known(p)).cloned().collect();
        let lost = self.cursor.as_deref().is_some_and(|p| !known(p));
        for p in &gone {
            self.selected.remove(p);
        }
        if lost {
            self.cursor = self.selected.iter().next().cloned();
        }
    }

    /// Opens or closes a folder, or a repository: that is read as it opens.
    fn toggle(&mut self, view: View, path: &str, open: Option<bool>) {
        let lazy = self.rows.iter().find(|r| r.path == path).is_some_and(|r| r.lazy);
        let now = !self.expanded.contains(path);
        let want = open.unwrap_or(now);
        let head = self.roots.iter().position(|root| !root.id.is_empty() && root.id == path);
        // Asked for again: what was said of the last time goes.
        if want && (lazy || head.is_some()) && self.manage.told() == Some(false) {
            self.manage.dismiss();
        }
        if let Some(at) = head.filter(|_| want) {
            self.roots[at].error = None;
            if self.roots[at].missing {
                let name = visible(&self.roots[at].name);
                return self.manage.tell(format!("{name}: {}", crate::app::projects::GONE));
            }
        }
        if want {
            self.expanded.insert(path.to_owned());
            if lazy {
                self.list_folder(view.waker(), path);
            }
        } else {
            self.expanded.remove(path);
        }
        self.rebuild();
    }

    /// Every folder closes; those that are repositories once none in them is
    /// open any more.
    pub(super) fn collapse_all(&mut self) {
        let heads: HashSet<String> = self.roots.iter().filter(|root| !root.id.is_empty()).map(|root| root.id.clone()).collect();
        if self.rows.iter().any(|row| row.folder && !heads.contains(&row.path) && self.expanded.contains(&row.path)) {
            self.expanded.retain(|path| heads.contains(path));
        } else {
            self.expanded.clear();
        }
        self.offset = 0.;
        self.rebuild();
        // The cursor goes with what it was in.
        while let Some(cursor) = self.cursor.take() {
            if self.rows.iter().any(|row| row.path == cursor) || !cursor.contains('/') {
                self.cursor = Some(cursor);
                break;
            }
            self.cursor = Some(parent_of(&cursor).to_owned());
        }
    }

    /// What starts with a dot shows, or not.
    fn show_hidden(&mut self, view: View, hidden: bool) {
        if self.hidden == hidden {
            return;
        }
        self.hidden = hidden;
        for at in 0..self.roots.len() {
            let opened = self.opened(&self.roots[at]);
            self.roots[at].list_anew(opened);
        }
        self.load(view.waker(), true);
        for path in self.expanded.clone() {
            if self.rows.iter().any(|r| r.path == path && r.lazy) {
                self.list_folder(view.waker(), &path);
            }
        }
    }
}

/// Why a folder of the tree did not open, for the bar under the tree.
fn why_unread(path: &str, issue: Issue) -> String {
    let name = visible(path.rsplit('/').next().unwrap_or(path));
    match issue {
        Issue::Offline | Issue::Busy | Issue::Slow | Issue::Update => issue.unlisted().to_owned(),
        Issue::Gone => format!("“{name}” is no longer there"),
        _ => format!("“{name}” could not be read"),
    }
}

/// What the empty state of a folder that could not be read offers.
const TRY_AGAIN: &str = "Try Again";
/// What it says while the files are read the first time.
const LOADING: &str = "Loading files…";

/// Where the tree's empty state stands in its list.
fn empty_room(list: Rect, scale: f64) -> Rect {
    let px = |v: f64| (v * scale).round() as i32;
    Rect { height: (list.height * 2 / 3).max(px(120.)).min(list.height), ..list }
}

struct Layout {
    title: Rect,
    /// The head's "…", at its end: Find file's close while that is open.
    more: Rect,
    find: Rect,
    list: Rect,
    /// The empty state's Try Again, where the folder could not be read.
    again: Option<Rect>,
    /// The bar under the tree, and its Undo.
    told: Option<(Rect, Option<Rect>)>,
    step: i32,
}
impl Layout {
    fn new(panel: Rect, scale: f64, tree: &Explorer) -> Self {
        let px = |n: f64| (scale * n).round() as i32;
        // The head: the folder's name, and "…" at its end.
        let more = Rect { x: panel.x + panel.width - px(34.), y: panel.y + px(6.), width: px(26.), height: px(26.) };
        let title = Rect {
            x: panel.x + px(12.),
            width: (more.x - px(8.) - panel.x - px(12.)).max(0),
            ..more
        };
        let find = Rect {
            x: panel.x + px(10.),
            y: title.y + title.height + px(4.),
            width: panel.width - px(20.),
            height: px(26.),
        };
        let y = find.y + find.height + px(6.);
        let bottom = panel.y + panel.height - px(4.);
        let told = tree.manage.told().map(|undo| {
            let bar = Rect { x: panel.x + px(6.), y: bottom - px(34.), width: panel.width - px(12.), height: px(34.) };
            // As the window's toast has its Undo: the words at its end.
            let button = undo.then(|| {
                let w = (crate::app::glyphs::Style::Heading.wide("Undo") * scale).ceil() as i32;
                Rect { x: bar.x + bar.width - px(12.) - w - px(6.), y: bar.y, width: w + px(12.), height: bar.height }
            });
            (bar, button)
        });
        let end = told.map_or(bottom, |(bar, _)| bar.y - px(4.));
        let list = Rect {
            x: panel.x + px(6.),
            y,
            width: panel.width - px(12.),
            height: (end - y).max(0),
        };
        let again = tree.failed().and_then(|why| crate::app::look::empty_at(empty_room(list, scale), why, Some(TRY_AGAIN), scale).button);
        Self {
            title,
            more,
            find,
            list,
            again,
            told,
            step: px(25.).max(1),
        }
    }
    fn count(&self) -> usize {
        (self.list.height / self.step) as usize
    }
    fn offset(&self, tree: &Explorer) -> usize {
        (tree.offset.round() as usize).min(tree.rows.len().saturating_sub(self.count()))
    }
    fn row(&self, tree: &Explorer, i: usize) -> Option<Rect> {
        let shown = i.checked_sub(self.offset(tree)).filter(|&n| n < self.count())?;
        Some(Rect { y: self.list.y + shown as i32 * self.step, height: self.step, ..self.list })
    }
    fn actions(&self, tree: &Explorer) -> impl Iterator<Item = (Action, Rect)> {
        let skip = self.offset(tree);
        let list = self.list;
        let step = self.step;
        let told = self.told.into_iter().flat_map(|(bar, undo)| undo.map(|u| (Action::Undo, u)).into_iter().chain([(Action::Told, bar)]));
        // "…" once the folder is read: it refreshes it too.
        let tools = tree.alone().map_or(tree.several(), |root| root.catalog.is_some());
        let rows = self.count().min(tree.rows.len().saturating_sub(skip));
        [(Action::Find, self.find)]
            .into_iter()
            .chain(tools.then_some((Action::More, self.more)))
            .chain(self.again.map(|r| (Action::Again, r)))
            .chain(told)
            .chain((0..rows).map(move |i| {
                (
                    Action::Row(i + skip),
                    Rect {
                        y: list.y + i as i32 * step,
                        height: step,
                        ..list
                    },
                )
            }))
    }
}

impl Explorer {
    /// What its empty state says where the folder could not be read.
    fn failed(&self) -> Option<&'static str> {
        let error = self.alone()?.error.filter(|_| self.rows.is_empty() && self.manage.naming_at(0).is_none())?;
        Some(error.unlisted())
    }

    /// Whether the one folder it is of is read for the first time, or again by
    /// Refresh, with nothing to show meanwhile.
    fn loading(&self) -> bool {
        self.rows.is_empty() && self.alone().is_some_and(|root| root.error.is_none() && root.pending.as_ref().map_or(root.catalog.is_none(), |job| !job.quiet || root.catalog.is_none()))
    }

    pub(super) fn describe(&self, panel: Rect, scale: f64, out: &mut String) {
        let l = Layout::new(panel, scale, self);
        if let Some(f) = &self.filter {
            f.describe(&l, out);
            return self.describe_told(&l, out);
        }
        if let (_, name, Some((r, on))) = self.titled(l.title, scale) {
            let _ = writeln!(out, "files head {r} {name} on {on}");
        }
        if self.loading() {
            let _ = writeln!(out, "explorer loading {}", l.list);
        }
        if self.focused {
            let _ = writeln!(out, "files tree-keys {}", l.list);
        }
        if self.hidden {
            let _ = writeln!(out, "files tree-hidden");
        }
        for (action, r) in l.actions(self) {
            match action {
                Action::Find => {
                    let _ = writeln!(out, "explorer find {r}");
                }
                Action::More => {
                    let _ = writeln!(out, "files tree-more {r}");
                }
                Action::Again => {
                    let _ = writeln!(out, "explorer again {r} {TRY_AGAIN}");
                }
                Action::Undo => {}
                Action::Told => self.describe_told(&l, out),
                Action::Row(i) => {
                    let Some(row) = self.rows.get(i) else { continue };
                    if let Some(field) = self.manage.naming_at(i) {
                        let _ = writeln!(out, "files tree-name {r} {}", field.describe());
                        continue;
                    }
                    let (kind, path) = (if row.folder { "folder" } else { "file" }, self.told_path(&row.path));
                    let _ = writeln!(out, "explorer-{kind} {path} {r}");
                    if let Some(root) = self.head(row) {
                        let open = if self.opened(root) { "open" } else { "folded" };
                        let says = [(root.missing, " missing"), (self.dotted(root), " changed"), (root.waited, " loading")];
                        let says: String = says.into_iter().filter(|(is, _)| *is).map(|(_, word)| word).collect();
                        let _ = writeln!(out, "explorer-root {path} {open}{says}");
                    }
                    if let Some(badge) = self.badge(row) {
                        let _ = writeln!(out, "explorer-status {path} {r} {}", badge.label());
                    }
                    if row.ignored && self.head(row).is_none() {
                        let _ = writeln!(out, "files tree-ignored {path}");
                    }
                    if self.selected.contains(&row.path) {
                        let _ = writeln!(out, "files tree-chosen {path}");
                    }
                    if self.manage.target() == Some(row.path.as_str()) {
                        let _ = writeln!(out, "files tree-drop {path}");
                    }
                }
            }
        }
    }

    fn describe_told(&self, l: &Layout, out: &mut String) {
        let Some((bar, undo)) = l.told else { return };
        if let Some(undo) = undo {
            let _ = writeln!(out, "files tree-undo {undo}");
        }
        let _ = writeln!(out, "files tree-told {bar} {}", self.manage.words().unwrap_or_default());
    }

    /// Whether a repository has the dot of a folder with changes inside, which
    /// it has while it is folded.
    fn dotted(&self, root: &Root) -> bool {
        root.changed && !self.opened(root)
    }

    /// Where a row's name is, before what stands at its end.
    fn name_at(&self, row: &Row, r: Rect, scale: f64) -> Rect {
        let px = |v: f64| (v * scale).round() as i32;
        let offset = (px(13.) * row.depth as i32).min(r.width / 2);
        let beside = match self.head(row) {
            Some(root) if root.waited => 62. + Style::Note.wide(LOADING),
            Some(root) if self.dotted(root) => 78.,
            _ if self.badge(row).is_some() => 78.,
            _ => 48.,
        };
        Rect { x: r.x + offset + px(2.) + px(40.), width: (r.width - offset - px(beside)).max(0), ..r }
    }

    /// What a row's tip tells, which the row does not: the folders it is in,
    /// or its name where that is cut. Of a repository where it is.
    fn tip_of(&self, at: usize, r: Rect, scale: f64) -> Option<Cow<'_, str>> {
        let row = self.rows.get(at)?;
        if let Some(root) = self.head(row) {
            let folder = visible(&root.source.at.folder);
            return Some(if root.missing { format!("{folder}\n{}", crate::app::projects::GONE).into() } else { folder.into() });
        }
        let label = self.label(row);
        let cut = (Style::Entry.wide(label) * scale).ceil() as i32 > self.name_at(row, r, scale).width;
        (cut || row.path != label).then(|| self.told_path(&row.path))
    }

    /// What the head says: the folder's name, for those of several
    /// repositories stand in the tree, and after it which branch its files are
    /// of, whose name gives way last: a worktree is mostly called after it.
    fn titled(&self, title: Rect, scale: f64) -> (Rect, &str, Option<(Rect, String)>) {
        let px = |n: f64| (scale * n).round() as i32;
        let wide = |style: Style, text: &str| (style.wide(text) * scale).ceil() as i32 + 1;
        let name = self.alone().and_then(|root| Path::new(root.top()).file_name()?.to_str()).unwrap_or("Files");
        let Some(on) = self.source.as_ref().and_then(|source| source.branch.as_deref()).filter(|on| !on.is_empty()).map(visible) else { return (title, name, None) };
        let least = px(10. + SIGN) + wide(Style::Note, &on).min(px(READ));
        let width = wide(Style::Heading, name).min((title.width - least).max(0));
        let from = width + px(10.);
        let r = Rect { x: title.x + from, width: (title.width - from).max(0), ..title };
        let said = cut_middle(Style::Note, &on, r.width - px(SIGN), scale).into_owned();
        (Rect { width, ..title }, name, Some((r, said)))
    }

    pub(super) fn draw(
        &self,
        view: View,
        panel: Rect,
        selected: Option<&str>,
        scale: f64,
        theme: &Theme,
        marks: &mut Vec<Mark<'_>>,
    ) {
        let mut p = Paint { marks, scale };
        let px = |v: f64| (v * scale).round() as i32;
        let c = &theme.chrome;
        let layout = Layout::new(panel, scale, self);
        if let Some(f) = &self.filter {
            f.draw(view, &layout, &mut p, theme);
            if let Some((bar, undo)) = layout.told {
                self.manage.draw_told(&mut p, bar, undo, false, theme);
            }
            return;
        }
        let (r, name, on) = self.titled(layout.title, scale);
        p.text(r, name, Style::Heading, Align::Start, c.label);
        if let Some((r, branch)) = on {
            p.sized(Rect { width: px(12.), ..r }, Icon::Branch, 11., c.tertiary);
            p.text(Rect { x: r.x + px(SIGN), width: r.width - px(SIGN), ..r }, &branch, Style::Note, Align::Start, c.tertiary);
        }
        // The window's one empty state: red only where the folder could not
        // be read.
        if self.rows.is_empty() && self.manage.naming_at(0).is_none() {
            let (icon, label, failed) = if let Some(why) = self.failed() {
                (Icon::Problem, why, true)
            } else if self.loading() {
                (Icon::Folder, LOADING, false)
            } else if self.source.is_none() {
                (Icon::Prompt, "Select a Terminal to see its files.", false)
            } else {
                (Icon::Folder, "No files in this folder.", false)
            };
            let again = failed.then(|| (TRY_AGAIN, crate::app::look::State::hover(self.hover == Some(Action::Again))));
            crate::app::look::empty(&mut p, empty_room(layout.list, scale), icon, label, failed, again, theme);
        }
        // Folders with a change inside get a dot, as the letters of a file.
        let mut changed: HashSet<(usize, &str)> = HashSet::new();
        for (at, root) in self.roots.iter().enumerate() {
            for path in root.badges.keys() {
                for (i, _) in path.match_indices('/') {
                    changed.insert((at, &path[..i]));
                }
            }
        }
        for (a, r) in layout.actions(self) {
            let hover = crate::app::look::lit(r, Some(a) == self.hover);
            let ink = if hover { c.label } else { c.secondary };
            if hover && !matches!(a, Action::Find | Action::Told | Action::Undo) {
                p.fill(r, 5., c.tile);
            }
            match a {
                // No key: ⌘P is Search's. Pressed, it is the field itself,
                // its lens and its words where they were.
                Action::Find => {
                    p.fill(r, crate::app::theme::scale::CONTROL, if hover { c.tile } else { c.hover });
                    p.sized(Rect { x: r.x + px(9.), width: px(14.), ..r }, Icon::Search, 14., c.tertiary);
                    p.text(filter::typed_in(r, scale), "Find file", Style::Entry, Align::Start, if hover { c.secondary } else { c.tertiary });
                }
                Action::More => p.icon(r, Icon::More, ink),
                // Drawn with the empty state it belongs to.
                Action::Again => {}
                Action::Told => self.manage.draw_told(&mut p, r, layout.told.and_then(|(_, u)| u), self.hover == Some(Action::Undo), theme),
                Action::Undo => {}
                Action::Row(i) => {
                    let Some(row) = self.rows.get(i) else { continue };
                    let chosen = self.selected.contains(&row.path);
                    if self.manage.target() == Some(row.path.as_str()) {
                        p.fill(r, 5., tint(theme.accent(), 70));
                        card::ring(&mut p, r, 5., theme);
                    } else if chosen {
                        p.fill(r, 5., if self.focused { tint(theme.accent(), 60) } else { c.focus });
                    } else if !row.folder && Some(row.path.as_str()) == selected {
                        p.fill(r, 5., c.focus);
                    }
                    let offset = (px(13.) * row.depth as i32).min(r.width / 2);
                    let start = r.x + offset + px(2.);
                    if row.folder {
                        let caret = if self.expanded.contains(&row.path) {
                            Icon::Down
                        } else {
                            Icon::Right
                        };
                        p.icon(
                            Rect {
                                x: start,
                                width: px(16.),
                                ..r
                            },
                            caret,
                            ink,
                        );
                    }
                    let dim = row.ignored || self.manage.moving(&row.path);
                    let icon = if row.folder { Icon::Folder } else { Icon::File };
                    let color = if dim { c.tertiary } else if row.folder { ink } else { c.secondary };
                    p.icon(
                        Rect {
                            x: start + px(16.),
                            width: px(20.),
                            ..r
                        },
                        icon,
                        color,
                    );
                    let field = Rect { x: start + px(38.), width: r.width - offset - px(42.), ..r };
                    if let Some(name) = self.manage.naming_at(i) {
                        manage::draw_name(view, name, &mut p, field, theme);
                        continue;
                    }
                    let (head, badge) = (self.head(row), self.badge(row));
                    let dotted = match head {
                        Some(root) => self.dotted(root),
                        None => row.folder && changed.contains(&(row.root, self.inner(row))) && !self.expanded.contains(&row.path),
                    };
                    if head.is_some_and(|root| root.waited) {
                        p.text(Rect { width: r.width - px(10.), ..r }, LOADING, Style::Note, Align::End, c.tertiary);
                    } else if dotted {
                        let d = px(6.);
                        let dot = Rect { x: r.x + r.width - px(17.) - d / 2, y: r.y + (r.height - d) / 2, width: d, height: d };
                        p.fill(dot, 3., tint(if theme.is_dark() { [241, 184, 112] } else { [143, 82, 20] }, 230));
                    }
                    if let Some(b) = badge {
                        b.draw(
                            &mut p,
                            Rect {
                                x: r.x + r.width - px(31.),
                                width: px(27.),
                                ..r
                            },
                            theme,
                        );
                    }
                    p.text(
                        self.name_at(row, r, scale),
                        self.label(row),
                        if head.is_some() { Style::Title } else { Style::Entry },
                        Align::Start,
                        if dim { c.tertiary } else { c.label },
                    );
                }
            }
        }
        let list = layout.list;
        if self.rows.len() > layout.count() {
            let h = (list.height * layout.count() as i32 / self.rows.len() as i32).max(px(18.));
            let y = (list.height - h) * layout.offset(self) as i32 / (self.rows.len() - layout.count()) as i32;
            p.fill(
                Rect {
                    x: panel.x + panel.width - px(5.),
                    y: list.y + y,
                    width: px(3.),
                    height: h,
                },
                1.5,
                tint(c.secondary, 95),
            );
        }
    }
}

impl Viewer {
    pub(super) fn sync_explorer(&mut self, view: View) {
        let (behind, keeps_up) = (self.behind(), self.keeps_up(view));
        let mut shown = false;
        if let Some(bar) = &self.bar {
            if let Some(panel) = bar.panel_area().filter(|_| bar.panel == sidebar::Panel::Files) {
                shown = true;
                self.explorer.sync(bar, &self.connection, self.shipping.chosen(), view);
                self.explorer.mark(view, |id| self.shipping.has_files(id));
                let temp = bar.files_in_front().and_then(|at| Some((at.terminal, bar.workspace_in_front().filter(|ws| ws.temp)?.folder.as_str())));
                if self.explorer.show_loose_folder(view, temp, panel, self.glyphs.scale) {
                    view.request_frame();
                }
                if let Some(file) = behind.and_then(|key| self.editors.file(key)).or(self.files.as_deref()) {
                    if self.explorer.follow_document(file, panel, self.glyphs.scale) {
                        view.request_frame();
                    }
                } else {
                    self.explorer.revealed = None;
                }
                self.explorer.in_front(view, self.key);
                if keeps_up {
                    self.explorer.again(view);
                }
            } else {
                self.explorer.leave();
            }
        }
        if shown {
            self.feed_tree_search(view);
        } else {
            self.explorer.focused = false;
        }
        self.tend_tree(view);
        self.tell_files_notes();
        self.tell_changes_notes();
        // Changes to notes that are not on the disk for long are said to
        // be: the window comes back for that while nothing else wakes it.
        if crate::app::line_notes::waiting_to_save() {
            view.waker().wake_after(std::time::Duration::from_millis(300));
        }
        let keys = self.panel_has_keys();
        let looks = keeps_up && self.changes.is_none();
        if let Some(file) = &mut self.files {
            file.panel_focus = keys;
            file.watch(view, looks);
        }
    }

    /// Opens a file of the tree: one of several repositories by the id of that.
    fn open_in_tree(&mut self, view: View, terminal: u32, path: &str, line: usize) {
        let Some((at, inner)) = self.explorer.within(path) else { return };
        match self.explorer.id_of(at).map(str::to_owned) {
            Some(id) => self.open_file_of(view, &id, terminal, inner.to_owned(), line),
            None => self.open_file(view, terminal, inner.to_owned(), line),
        }
    }

    /// A press anywhere but on the tree takes the keys from it; a name
    /// being written there is kept, as leaving a field keeps it.
    pub(super) fn tree_pointed(&mut self, view: View, event: &Event) {
        let Event::Mouse(m) = event else { return };
        if m.kind != MouseKind::Down {
            return;
        }
        let inside = self
            .bar
            .as_ref()
            .and_then(|bar| bar.panel_area().filter(|_| bar.panel == sidebar::Panel::Files))
            .is_some_and(|panel| panel.contains(m.x, m.y));
        if !inside {
            if self.explorer.manage.naming() {
                self.commit_name(view);
            }
            if std::mem::take(&mut self.explorer.focused) {
                view.request_frame();
            }
        }
    }

    /// The keyboard leaves the tree, as with a press outside it: a name that
    /// is written there is the file's, and its search goes.
    pub(super) fn tree_lets_go(&mut self, view: View) {
        if self.explorer.manage.naming() {
            self.commit_name(view);
        }
        self.explorer.filter = None;
        self.explorer.focused = false;
    }

    /// The tree has the keyboard, at the row that had it last or else at its
    /// first; whether it takes it.
    pub(super) fn tree_takes_keys(&mut self) -> bool {
        let tree = &mut self.explorer;
        let stands = tree.cursor.as_ref().is_some_and(|path| tree.rows.iter().any(|row| &row.path == path));
        if !stands && let Some(first) = tree.rows.first().map(|row| row.path.clone()) {
            tree.select_only(&first);
        }
        tree.focused = !tree.rows.is_empty();
        tree.focused
    }

    /// As the pointer goes over the panel's edge, what it was on at the side
    /// it leaves is lit no more, and its tip goes: the side it comes to
    /// takes every move from there on.
    pub(super) fn cross_panel(&mut self, view: View, event: &Event) {
        let Event::Mouse(m) = event else { return };
        let Some(bar) = self.bar.as_ref().filter(|_| m.kind == MouseKind::Moved) else { return };
        let over = bar.panel_area().is_some_and(|panel| panel.contains(m.x, m.y)) && !bar.panel_grip(m.x, m.y);
        if std::mem::replace(&mut self.explorer.pointed, over) == over {
            return;
        }
        view.tool_tip(None);
        if over {
            self.file_input(view, &Event::Left);
            self.changes_input(view, &Event::Left);
            self.chat_input(view, &Event::Left);
        } else {
            self.shipping_input(view, &Event::Left);
            self.explorer_input(view, &Event::Left);
            self.devices_input(view, &Event::Left);
        }
        view.request_frame();
    }

    pub(super) fn explorer_input(&mut self, view: View, event: &Event) -> bool {
        if matches!(
            event,
            Event::Left | Event::Resized { .. } | Event::Focus(false) | Event::Command(_)
        ) {
            self.explorer.hover = None;
            if !matches!(event, Event::Focus(false)) {
                self.explorer.pressed = None;
            }
        }
        if self.card_in_front()
            || self.files.as_ref().is_some_and(|file| !file.alongside_tree())
            || self.changes.as_ref().is_some_and(|changes| !changes.can_switch())
            || self.pressed.is_some()
            || self.held.is_some()
        {
            return false;
        }
        let Some(bar) = &self.bar else { return false };
        let Some(panel) = bar.panel_area().filter(|_| bar.panel == sidebar::Panel::Files) else { return false };
        if self.tree_keys(view, event, panel) {
            return true;
        }
        let Some(bar) = &self.bar else { return false };
        let layout = Layout::new(panel, self.glyphs.scale, &self.explorer);
        let tree = &mut self.explorer;
        if let Event::Scroll(scroll) = event
            && panel.contains(scroll.x, scroll.y)
        {
            let delta = if scroll.precise {
                scroll.dy * self.glyphs.scale / f64::from(layout.step)
            } else {
                scroll.dy
            };
            tree.offset = crate::between(tree.offset - delta, 0., tree.rows.len().saturating_sub(layout.count()) as f64);
            tree.hover = None;
            if !tree.manage.dragging() {
                tree.pressed = None;
            }
            view.request_frame();
            return true;
        }
        let Event::Mouse(m) = event else { return false };
        let inside = panel.contains(m.x, m.y) && !bar.panel_grip(m.x, m.y);
        if !inside && tree.pressed.is_none() {
            if tree.hover.take().is_some() {
                view.request_frame();
            }
            return false;
        }
        let at = layout.actions(tree).find(|(_, r)| r.contains(m.x, m.y));
        let hit = at.map(|(a, _)| a);
        let active = tree
            .source
            .as_ref()
            .filter(|source| source.current(&self.connection, bar))
            .map(|s| s.at.terminal);
        if tree.manage.naming() && matches!(m.kind, MouseKind::Down | MouseKind::Up | MouseKind::Dragged) && self.name_mouse(view, m, &layout) {
            return true;
        }
        let tree = &mut self.explorer;
        match m.kind {
            MouseKind::Moved | MouseKind::Dragged => {
                if m.kind == MouseKind::Dragged
                    && let Some(Action::Row(i)) = tree.pressed
                {
                    return self.drag_rows(view, i, m, &layout);
                }
                if tree.hover != hit {
                    tree.hover = hit;
                    view.request_frame();
                }
                let tip = at.and_then(|(a, r)| match a {
                    Action::More => Some("More".into()),
                    Action::Row(i) => tree.tip_of(i, r, self.glyphs.scale),
                    _ => None,
                });
                view.tool_tip(tip.as_deref());
                native::set_pointer(if hit.is_some_and(|a| a != Action::Told) { Pointer::Link } else { Pointer::Arrow });
                self.forget_pointer(view);
            }
            MouseKind::Down if m.second() => {
                tree.focused = true;
                match hit {
                    Some(Action::Row(i)) => {
                        if let Some(row) = tree.rows.get(i)
                            && !tree.selected.contains(&row.path)
                        {
                            let path = row.path.clone();
                            tree.select_only(&path);
                        }
                        self.file_menu(view, Some(i));
                    }
                    Some(Action::Find | Action::More | Action::Again | Action::Undo | Action::Told) => {}
                    None => self.file_menu(view, None),
                }
                view.request_frame();
            }
            MouseKind::Down if m.button == 0 => {
                tree.pressed = hit;
                if matches!(hit, None | Some(Action::Row(_))) {
                    tree.focused = true;
                }
                if hit.is_none() && inside && m.y > f64::from(layout.list.y) {
                    tree.selected.clear();
                }
                if let Some(Action::Row(i)) = hit {
                    tree.manage.press(m.x, m.y, i);
                    if m.clicks == 2
                        && let Some(row) = tree.rows.get(i).filter(|r| !r.folder)
                        && let Some(id) = active
                    {
                        // Twice on a file: its text takes the keys.
                        let path = row.path.clone();
                        tree.pressed = None;
                        tree.focused = false;
                        self.open_in_tree(view, id, &path, 1);
                    }
                }
                view.request_frame();
            }
            MouseKind::Up if m.button == 0 => {
                if tree.manage.dragging() {
                    self.drop_rows(view, &layout);
                    return true;
                }
                tree.manage.release();
                let Some(action) = tree.pressed.take().filter(|a| Some(*a) == hit) else {
                    return true;
                };
                let Some(id) = active else { return true };
                match action {
                    Action::Find => self.find_in_tree(view, None),
                    Action::More => self.tree_menu(view, layout.more),
                    Action::Again => tree.load(view.waker(), false),
                    Action::Undo => self.undo_in_tree(view),
                    Action::Told => tree.manage.dismiss(),
                    Action::Row(i) => {
                        let Some(row) = tree.rows.get(i) else { return true };
                        let (path, folder) = (row.path.clone(), row.folder);
                        let command = m.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && m.modifiers & modifiers::CONTROL != 0;
                        let shift = m.modifiers & modifiers::SHIFT != 0;
                        if command || shift {
                            tree.choose(&path, command, shift);
                        } else {
                            tree.select_only(&path);
                            if folder {
                                tree.toggle(view, &path, None);
                                tree.offset = layout.offset(tree) as f64;
                            } else {
                                // A file takes the keys, as it did before
                                // the tree had any.
                                tree.focused = false;
                                self.open_in_tree(view, id, &path, 1);
                            }
                        }
                    }
                }
                view.request_frame();
            }
            _ => {}
        }
        true
    }
}

impl Explorer {
    /// Chooses a row with Command (one more, or one less) or Shift (all
    /// from the last one chosen).
    fn choose(&mut self, path: &str, command: bool, shift: bool) {
        if shift
            && let Some(anchor) = &self.anchor
            && let (Some(a), Some(b)) = (self.rows.iter().position(|r| &r.path == anchor), self.rows.iter().position(|r| r.path == path))
        {
            if !command {
                self.selected.clear();
            }
            self.selected.extend(self.between(a, b));
        } else if !self.selected.remove(path) {
            self.selected.insert(path.to_owned());
            self.anchor = Some(path.to_owned());
        }
        self.cursor = Some(path.to_owned());
    }

    /// The rows from one to another, for a range. A repository on the way
    /// between files of two is not one of them.
    fn between(&self, a: usize, b: usize) -> Vec<String> {
        let rows = || self.rows[a.min(b)..=a.max(b)].iter().map(|row| &row.path);
        let files: Vec<String> = rows().filter(|path| !path.is_empty() && !self.heads(path)).cloned().collect();
        if files.is_empty() { rows().cloned().collect() } else { files }
    }

    /// What is chosen, top first, with what is inside a folder chosen
    /// too left out: it goes with its folder. A repository chosen together
    /// with files is not one of them.
    fn chosen(&self) -> Vec<String> {
        let mut paths: Vec<String> = self.selected.iter().cloned().collect();
        if paths.is_empty()
            && let Some(cursor) = &self.cursor
        {
            paths.push(cursor.clone());
        }
        if paths.iter().any(|path| !self.heads(path)) {
            paths.retain(|path| !self.heads(path));
        }
        let all = paths.clone();
        paths.retain(|p| !all.iter().any(|q| p.starts_with(&format!("{q}/"))));
        paths
    }
}
