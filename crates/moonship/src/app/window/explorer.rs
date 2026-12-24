//! The tree of the folder of the Terminal in front, beside the live panes.
//! It lists what that computer's Core tells, opens a file through the
//! editor's own checks, and since 0.29 makes, renames, moves, duplicates
//! and puts in the trash through the same Core: never a path read here as
//! if it were this computer's.
mod filter;
mod manage;
mod menu;
mod status;
use super::*;
use crate::app::card::{self, Paint, tint};
use crate::app::icons::Icon;
use crate::app::text_field::visible;
use crate::review::files::{self, Act, Answer, Call, Catalog, Issue, Kind};
use std::{
    collections::{BTreeSet, HashSet},
    fmt::Write as _,
    time::{Duration, Instant},
};

/// The longest a listing is waited for.
const LISTING_LONGEST: Duration = Duration::from_secs(60);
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
            && bar.files_in_front().as_ref() == Some(&self.at)
    }
}

struct Reading {
    source: Source,
    /// The list, or none where it is as it was.
    reply: mpsc::Receiver<files::Result<Option<Catalog>>>,
    asked: Instant,
    status: mpsc::Receiver<status::Changes>,
    /// Listed again by itself: what shows stays unless it changed.
    quiet: bool,
}

/// A folder the list does not go into, being listed.
struct Listing {
    source: Source,
    path: String,
    reply: mpsc::Receiver<files::Result<Answer>>,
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
    pending: Option<Reading>,
    recent: VecDeque<Position>,
    badges: status::Changes,
    badges_pending: Option<(Source, mpsc::Receiver<status::Changes>)>,
    filter: Option<filter::Filter>,
    menu: Option<menu::Target>,
    catalog: Option<Arc<Catalog>>,
    error: Option<Issue>,
    /// The tab, and its file, revealed last: a tab showing another file,
    /// as a picture flipped to the next, is revealed again.
    revealed: Option<(u64, String)>,
    /// The Terminal of a temp project whose folder was opened in the tree,
    /// and that folder: once, so that closing it by hand holds.
    temp_shown: Option<(u32, String)>,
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
    /// What the folders listed when opened hold, by their path.
    folders: HashMap<String, Vec<(String, Kind)>>,
    listings: Vec<Listing>,
    /// When the project was last listed, what that cost, and the stamp of
    /// the list.
    listed: Option<Instant>,
    cost: Duration,
    stamp: Option<files::Key>,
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
    path: String,
    depth: usize,
    folder: bool,
    /// What it holds is listed only when it is opened.
    lazy: bool,
    ignored: bool,
}
impl Row {
    fn label(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

/// The folder a path is in, or "" at the top.
fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The rows of the folder `prefix` (empty, or ending in "/"), with those of
/// the folders opened in it. Catalog paths are sorted: a directory owns a
/// contiguous run, including when a file such as "app.rs" sits next to
/// "app/".
fn expand(tree: &Explorer, catalog: &Catalog, prefix: &str, depth: usize, ignored: bool, rows: &mut Vec<Row>) {
    let start = prefix.len();
    let paths = &catalog.paths;
    let first = paths.partition_point(|p| p.as_str() < prefix);
    let mut dirs: Vec<Row> = vec![];
    let mut leaves: Vec<Row> = vec![];
    let mut names = HashSet::new();
    let mut i = first;
    while let Some(path) = paths.get(i).filter(|path| path.starts_with(prefix)) {
        let Some(relative) = path.get(start..).and_then(|rest| rest.find('/')) else {
            leaves.push(Row { path: path.clone(), depth, folder: false, lazy: false, ignored });
            i += 1;
            continue;
        };
        let end = start + relative;
        let dir = &path[..end];
        names.insert(dir.to_owned());
        dirs.push(Row { path: dir.to_owned(), depth, folder: true, lazy: false, ignored });
        let sub = &path[..=end];
        i += paths[i..].partition_point(|p| p.starts_with(sub));
    }
    let at = catalog.lazy.partition_point(|l| l.path.as_str() < prefix);
    for lazy in catalog.lazy[at..].iter().take_while(|l| l.path.starts_with(prefix)) {
        if lazy.path[start..].contains('/') || !names.insert(lazy.path.clone()) {
            continue;
        }
        let row = Row { path: lazy.path.clone(), depth, folder: lazy.folder, lazy: lazy.folder, ignored: ignored || lazy.ignored };
        if lazy.folder { dirs.push(row) } else { leaves.push(row) }
    }
    if let Some(held) = tree.folders.get(prefix.trim_end_matches('/')) {
        for (name, kind) in held {
            let path = format!("{prefix}{name}");
            if !names.insert(path.clone()) || paths.binary_search(&path).is_ok() {
                continue;
            }
            let folder = *kind == Kind::Folder;
            let row = Row { path, depth, folder, lazy: folder, ignored };
            if folder { dirs.push(row) } else { leaves.push(row) }
        }
    }
    let order = |a: &Row, b: &Row| status::natural(a.label(), b.label());
    dirs.sort_unstable_by(order);
    leaves.sort_unstable_by(order);
    for dir in dirs {
        let show = tree.expanded.contains(&dir.path);
        let (sub, ignored) = (format!("{}/", dir.path), dir.ignored);
        rows.push(dir);
        if show {
            expand(tree, catalog, &sub, depth + 1, ignored, rows);
        }
    }
    rows.extend(leaves);
}

impl Explorer {
    /// Whether its search has the keyboard, as it does while it is open.
    pub(super) fn searching(&self) -> bool {
        self.filter.is_some()
    }

    pub(super) fn catalog(&self, computer: &Connection, bar: &Bar, at: &sidebar::Stand) -> Option<Arc<Catalog>> {
        let source = self.source.as_ref()?;
        if source.at != *at || !source.current(computer, bar) {
            return None;
        }
        self.catalog.clone()
    }

    fn rebuild(&mut self) {
        self.pressed = None;
        self.hover = None;
        let mut rows = vec![];
        if let Some(catalog) = &self.catalog {
            expand(self, catalog, "", 0, false, &mut rows);
        }
        self.rows = rows;
        self.manage.place(&mut self.rows);
    }

    /// A temp project in a folder inside a repository: the tree is the
    /// repository's, as for every Terminal there, and opens at that folder,
    /// once for each time its Terminal comes in front.
    fn show_temp_folder(&mut self, view: View, temp: Option<(u32, &str)>, panel: Rect, scale: f64) -> bool {
        let Some((terminal, folder)) = temp else {
            self.temp_shown = None;
            return false;
        };
        let (Some(catalog), Some(source)) = (&self.catalog, &self.source) else { return false };
        if source.at.terminal != terminal || self.pressed.is_some() || self.menu.is_some() || self.filter.is_some() || self.manage.busy() {
            return false;
        }
        let Some(inside) = Path::new(folder).strip_prefix(&catalog.root).ok().and_then(Path::to_str).filter(|inside| !inside.is_empty()) else { return false };
        let shown = (terminal, inside.to_owned());
        if self.temp_shown.as_ref() == Some(&shown) {
            return false;
        }
        let inside = shown.1.clone();
        self.temp_shown = Some(shown);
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

    /// Reveal a document opened from a diff, search result or another tab
    /// once. Later typing must respect a manual collapse or scroll.
    fn follow_document(&mut self, file: &crate::app::files::Files, panel: Rect, scale: f64) -> bool {
        if self.revealed.as_ref().is_some_and(|(tab, path)| *tab == file.tab && Some(path.as_str()) == file.path())
            || self.pressed.is_some()
            || self.menu.is_some()
            || self.filter.is_some()
            || self.manage.busy()
            || !self.source.as_ref().is_some_and(|s| s.same_folder(&file.connection, &file.folder))
        {
            return false;
        }
        let (Some(path), Some(_)) = (file.path(), &self.catalog) else { return false };
        let path = path.to_owned();
        self.revealed = Some((file.tab, path.clone()));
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

    /// Lists the project whole.
    fn load(&mut self, waker: Waker, quiet: bool) {
        self.load_since(waker, quiet, None);
    }

    /// Lists the project; given the stamp of the list it has, a computer
    /// says only whether that is still it.
    fn load_since(&mut self, waker: Waker, quiet: bool, known: Option<files::Key>) {
        let Some(source) = &self.source else { return };
        let computer = source.computer.clone();
        let hidden = self.hidden;
        let list = source.at.call();
        let (tx, rx) = mpsc::channel();
        if !quiet {
            self.error = None;
            self.badges_pending = None;
        }
        let (tx_badges, rx_badges) = mpsc::channel();
        let at = source.clone();
        self.listed = Some(Instant::now());
        self.pending = Some(Reading { status: rx_badges, source: source.clone(), reply: rx, quiet, asked: Instant::now() });
        if std::thread::Builder::new()
            .name("explorer".into())
            .spawn(move || {
                let ask = |call: Call| {
                    computer
                        .stream(false)
                        .map_err(|_| Issue::Offline)
                        .and_then(|s| files::run(s, computer.remote(), call))
                        .and_then(|answer| match answer {
                            Answer::List(catalog) => Ok(Some(catalog)),
                            Answer::Unchanged => Ok(None),
                            _ => Err(Issue::Changed),
                        })
                };
                // A computer of before 0.29 lists its files alone.
                let result = match ask(list.clone().act([0; 32], Act::List { hidden, known })) {
                    Err(Issue::Update) => ask(list),
                    other => other,
                };
                let root = result.as_ref().ok().and_then(Option::as_ref).filter(|c| c.git).map(|c| c.root.clone());
                if tx.send(result).is_ok() {
                    waker.wake();
                    if let Some(root) = root
                        && let Some(status) = status::read(&at, &root)
                        && tx_badges.send(status).is_ok()
                    {
                        waker.wake();
                    }
                }
            })
            .is_err()
        {
            self.pending = None;
            self.error = Some(Issue::Busy);
        }
    }

    /// Asks what a folder the list does not go into holds.
    fn list_folder(&mut self, waker: Waker, path: &str) {
        let (Some(source), Some(catalog)) = (&self.source, &self.catalog) else { return };
        if !catalog.whole || self.listings.iter().any(|l| l.path == path) {
            return;
        }
        let computer = source.computer.clone();
        let call = source.at.call().act(catalog.project, Act::Folder { path: path.to_owned(), hidden: self.hidden });
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("explorer-folder".into()).spawn(move || {
            let result = computer.stream(false).map_err(|_| Issue::Offline).and_then(|s| files::run(s, computer.remote(), call));
            if tx.send(result).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.listings.push(Listing { source: source.clone(), path: path.to_owned(), reply: rx });
        }
    }

    /// The panel looked at the workspace again, `looks` times by now.
    pub(super) fn follow(&mut self, view: View, computer: &Connection, folder: &str, looks: u64) {
        if std::mem::replace(&mut self.looks, looks) != looks && self.pending.is_none() {
            self.refresh_changes(view, computer, folder);
        }
    }

    // A successful save changes Git status even when every file name
    // remains the same. Keep the visible tree, filter and expansion.
    pub(super) fn refresh_changes(&mut self, view: View, computer: &Connection, folder: &str) {
        let Some(source) = self.source.as_ref().filter(|s| s.same_folder(computer, folder)) else { return };
        if self.pending.is_some() {
            return;
        }
        // A file the agent wrote, or one it took away, shows: the list is
        // asked for again, at most every other second, and less often as
        // a listing costs more.
        let wait = self.cost.saturating_mul(WRITING_SHARE).clamp(WRITING, LONGEST);
        if self.catalog.is_some() && self.listed.is_none_or(|at| at.elapsed() >= wait) {
            self.fresh(view);
            return;
        }
        let Some(catalog) = self.catalog.as_ref().filter(|c| c.git) else { return };
        let root = catalog.root.clone();
        let at = source.clone();
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        self.badges_pending = Some((source.clone(), rx));
        let _ = std::thread::Builder::new().name("file-status".into()).spawn(move || {
            if let Some(status) = status::read(&at, &root)
                && tx.send(status).is_ok()
            {
                waker.wake();
            }
        });
    }

    /// Lists again what shows, as it may have changed, once in a while:
    /// as often as what the last listing cost allows, and over a link
    /// nothing comes back while what the tree shows is as it was; the
    /// folders open that the listing does not go into, too.
    fn again(&mut self, view: View) {
        let wait = self.cost.saturating_mul(SHARE).clamp(AGAIN, LONGEST);
        let due = self.listed.map(|at| at + wait);
        if self.pending.is_none() && self.catalog.is_some() && !self.manage.busy() && due.is_none_or(|due| Instant::now() >= due) {
            self.load_since(view.waker(), true, self.stamp);
            self.list_open(view);
            return;
        }
        // Woken once for when it is due.
        if let Some(due) = due.filter(|due| self.waking != Some(*due)) {
            self.waking = Some(due);
            view.waker().wake_after(due.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
    }

    /// Lists the project whole, and the folders open that it does not go
    /// into: the window came to the front, or the agent wrote.
    fn fresh(&mut self, view: View) {
        if self.pending.is_some() || self.catalog.is_none() || self.manage.busy() {
            return;
        }
        self.load(view.waker(), true);
        self.list_open(view);
    }

    /// The folders open that a listing does not go into, listed again.
    fn list_open(&mut self, view: View) {
        let open: Vec<String> = self.folders.keys().filter(|p| p.is_empty() || self.expanded.contains(*p)).cloned().collect();
        self.folders.retain(|p, _| open.contains(p));
        for path in open {
            self.list_folder(view.waker(), &path);
        }
    }

    /// The window came to the front: what shows is listed again.
    fn in_front(&mut self, view: View, key: bool) {
        if key && !std::mem::replace(&mut self.front, key) {
            self.fresh(view);
        }
        self.front = key;
    }

    fn clear_details(&mut self) {
        self.badges.clear();
        self.badges_pending = None;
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
        self.revealed = None;
        self.focused = false;
        if let Some(source) = self.source.take() {
            self.recent
                .retain(|p| !p.source.computer.retired() && !p.source.computer.stale());
            if !source.computer.retired() && !source.computer.stale() && (!self.expanded.is_empty() || self.offset > 0.)
            {
                self.recent.push_front(Position {
                    source,
                    expanded: std::mem::take(&mut self.expanded),
                    offset: self.offset,
                });
                self.recent.truncate(16);
            }
            self.expanded.clear();
            self.offset = 0.;
            self.error = None;
            self.catalog = None;
            self.rows = vec![];
            self.hover = None;
            self.pressed = None;
            self.folders.clear();
            self.listings.clear();
            self.selected.clear();
            self.cursor = None;
            self.anchor = None;
            self.manage = manage::Manage::default();
        }
    }

    pub(super) fn sync(&mut self, bar: &Bar, computer: &Connection, view: View) {
        if computer.retired() || computer.stale() {
            self.leave();
            self.pending = None;
            return;
        }
        let Some(at) = bar.files_in_front() else {
            self.leave();
            return;
        };
        let folder = at.folder.as_str();
        let branch = bar.branch_in_front();
        if let Some(source) = &mut self.source
            && source.same_folder(computer, folder)
        {
            if source.branch.as_deref() != branch {
                // The first directory read and project listing can race.
                // Only a subsequent switch invalidates file names. Preserve
                // disclosure, scroll position and any open editor draft.
                if source.branch.is_some() {
                    self.catalog = None;
                    self.rows.clear();
                    self.badges.clear();
                    self.badges_pending = None;
                    self.filter = None;
                    self.menu = None;
                    self.pressed = None;
                    self.hover = None;
                    self.error = None;
                    self.folders.clear();
                    self.listings.clear();
                    self.manage = manage::Manage::default();
                } else if let Some(job) = &mut self.pending
                    && job.source.same_folder(computer, folder)
                {
                    job.source.branch = branch.map(str::to_owned);
                }
                source.branch = branch.map(str::to_owned);
            }
            if source.at != at {
                // File operations still carry the new terminal, the live
                // directory and the host's project and revision keys.
                source.at = at.clone();
                self.filter = None;
                self.menu = None;
                self.hover = None;
                self.pressed = None;
                self.error = None;
            }
        } else {
            self.leave();
            if let Some(i) = self.recent.iter().position(|p| p.source.same_folder(computer, folder))
                && let Some(pos) = self.recent.remove(i)
            {
                self.expanded = pos.expanded;
                self.offset = pos.offset;
            }
            self.source = Some(Source {
                computer: computer.clone(),
                at: at.clone(),
                branch: branch.map(str::to_owned),
            });
        }
        // During rapid tab changes keep at most one read in progress on
        // this route. Ignore its result if the source has changed.
        if self
            .pending
            .as_ref()
            .is_some_and(|job| !computer.same(&job.source.computer))
        {
            self.pending = None;
        }
        if let Some(job) = &self.pending {
            let result = match job.reply.try_recv() {
                // A listing that never comes, as of a mount that stopped
                // answering, is given up: the next may go.
                Err(mpsc::TryRecvError::Empty) if job.asked.elapsed() >= LISTING_LONGEST => Some(Err(Issue::Slow)),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(Issue::Offline)),
                Ok(result) => Some(result),
            };
            if let Some(result) = result {
                let current = job.source.current(computer, bar);
                self.cost = job.asked.elapsed();
                if let Some(job) = self.pending.take()
                    && current
                {
                    match result {
                        // As it was: nothing to do.
                        Ok(None) => {}
                        Ok(Some(catalog)) => self.listed(view, job, Ok(catalog)),
                        Err(issue) => self.listed(view, job, Err(issue)),
                    }
                }
            }
        }
        if let Some((source, rx)) = &self.badges_pending {
            match rx.try_recv() {
                Ok(status) if source.same_folder(computer, folder) && source.branch.as_deref() == branch => {
                    if status.len() != self.badges.len() || status.iter().any(|(k, v)| self.badges.get(k).map(|b| b.label()) != Some(v.label())) {
                        view.request_frame();
                    }
                    self.badges = status;
                    self.badges_pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                _ => self.badges_pending = None,
            }
        }
        let mut changed = false;
        let mut unread = Vec::new();
        let catalog = self.catalog.clone();
        self.listings.retain(|l| {
            let result = match l.reply.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return true,
                Ok(result) => result,
                Err(_) => Err(Issue::Offline),
            };
            if l.source.same_folder(computer, folder) && catalog.is_some() {
                match result {
                    Ok(Answer::Entries(list)) if self.folders.get(&l.path) != Some(&list) => {
                        self.folders.insert(l.path.clone(), list);
                        changed = true;
                    }
                    Ok(_) => {}
                    Err(issue) => unread.push((l.path.clone(), issue)),
                }
            }
            false
        });
        // A folder that could not be read closes again and says so: the
        // next press asks for it once more. One listed before keeps what it
        // showed.
        for (path, issue) in unread {
            if !self.folders.contains_key(&path) && self.expanded.remove(&path) {
                // A bar that offers an Undo stays for its time.
                if self.manage.told() != Some(true) {
                    self.manage.tell(why_unread(&path, issue));
                }
                changed = true;
            }
        }
        if changed {
            self.rebuild();
            view.request_frame();
        }
        if self.pending.is_none() && self.catalog.is_none() && self.error.is_none() {
            self.load(view.waker(), false);
        }
    }

    /// The project's list came: a quiet one changes what shows only where
    /// it differs, and keeps the place, what is open and what is chosen.
    fn listed(&mut self, view: View, job: Reading, result: files::Result<Catalog>) {
        if let Ok(catalog) = &result {
            self.stamp = Some(catalog.stamp).filter(|s| *s != [0; 32]);
        }
        match result {
            Ok(catalog) if job.quiet => {
                let same = self.catalog.as_deref().is_some_and(|c| c.project == catalog.project && c.paths == catalog.paths && c.lazy == catalog.lazy && c.hidden == catalog.hidden);
                self.badges_pending = Some((job.source, job.status));
                if same {
                    return;
                }
                self.catalog = Some(Arc::new(catalog));
                self.error = None;
            }
            Ok(catalog) => {
                // A search opened while it was read, the first time or by
                // Refresh, goes on with what was typed, among what is there
                // now.
                let filter = self.filter.take().map(filter::Filter::anew);
                self.clear_details();
                self.filter = filter;
                self.catalog = Some(Arc::new(catalog));
                self.badges_pending = Some((job.source, job.status));
            }
            // A list asked again by itself that did not come leaves the
            // last one in sight.
            Err(_) if job.quiet && self.catalog.is_some() => return,
            Err(issue) => {
                self.clear_details();
                self.error = Some(issue);
                self.catalog = None;
            }
        }
        self.rebuild();
        self.keep_choice();
        self.choose_made();
        view.request_frame();
    }

    /// What was chosen and is no longer there is chosen no more.
    fn keep_choice(&mut self) {
        let shown: HashSet<&str> = self.rows.iter().map(|r| r.path.as_str()).collect();
        let known = |p: &str| shown.contains(p) || self.catalog.as_deref().is_some_and(|c| c.paths.binary_search_by(|x| x.as_str().cmp(p)).is_ok());
        self.selected.retain(|p| known(p));
        if self.cursor.as_deref().is_some_and(|p| !known(p)) {
            self.cursor = self.selected.iter().next().cloned();
        }
    }

    /// Opens or closes a folder.
    fn toggle(&mut self, view: View, path: &str, open: Option<bool>) {
        let lazy = self.rows.iter().find(|r| r.path == path).is_some_and(|r| r.lazy);
        let now = !self.expanded.contains(path);
        let want = open.unwrap_or(now);
        if want {
            self.expanded.insert(path.to_owned());
            if lazy {
                // Asked for again: what was said of the last time goes.
                if self.manage.told() == Some(false) {
                    self.manage.dismiss();
                }
                self.list_folder(view.waker(), path);
            }
        } else {
            self.expanded.remove(path);
        }
        self.rebuild();
    }

    /// Every folder closes.
    pub(super) fn collapse_all(&mut self) {
        self.expanded.clear();
        self.offset = 0.;
        self.rebuild();
        if let Some(cursor) = self.cursor.take() {
            let top = cursor.split('/').next().unwrap_or_default().to_owned();
            self.cursor = Some(top);
        }
    }

    /// What starts with a dot shows, or not.
    fn show_hidden(&mut self, view: View, hidden: bool) {
        if self.hidden == hidden {
            return;
        }
        self.hidden = hidden;
        self.folders.clear();
        self.listings.clear();
        self.pending = None;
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
        let tools = tree.catalog.is_some();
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
        let error = self.error.filter(|_| self.rows.is_empty() && self.manage.naming_at(0).is_none())?;
        Some(error.unlisted())
    }

    pub(super) fn describe(&self, panel: Rect, scale: f64, out: &mut String) {
        let l = Layout::new(panel, scale, self);
        if let Some(f) = &self.filter {
            return f.describe(&l, out);
        }
        if self.rows.is_empty() && self.pending.as_ref().is_some_and(|p| !p.quiet) {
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
                Action::Undo => {
                    let _ = writeln!(out, "files tree-undo {r}");
                }
                Action::Told => {
                    let _ = writeln!(out, "files tree-told {r} {}", self.manage.words().unwrap_or_default());
                }
                Action::Row(i) => {
                    let Some(row) = self.rows.get(i) else { continue };
                    if let Some(field) = self.manage.naming_at(i) {
                        let _ = writeln!(out, "files tree-name {r} {}", field.describe());
                        continue;
                    }
                    let kind = if row.folder { "folder" } else { "file" };
                    let _ = writeln!(out, "explorer-{kind} {} {r}", row.path);
                    if let Some(badge) = self.badges.get(&row.path) {
                        let _ = writeln!(out, "explorer-status {} {r} {}", row.path, badge.label());
                    }
                    if row.ignored {
                        let _ = writeln!(out, "files tree-ignored {}", row.path);
                    }
                    if self.selected.contains(&row.path) {
                        let _ = writeln!(out, "files tree-chosen {}", row.path);
                    }
                    if self.manage.target() == Some(row.path.as_str()) {
                        let _ = writeln!(out, "files tree-drop {}", row.path);
                    }
                }
            }
        }
    }

    /// Where a row's name is, before its badge.
    fn name_at(&self, row: &Row, r: Rect, scale: f64) -> Rect {
        let px = |v: f64| (v * scale).round() as i32;
        let offset = (px(13.) * row.depth as i32).min(r.width / 2);
        let beside = if self.badges.contains_key(&row.path) { 78. } else { 48. };
        Rect { x: r.x + offset + px(2.) + px(40.), width: r.width - offset - px(beside), ..r }
    }

    /// What a row's tip tells, which the row does not: the folders it is in,
    /// or its name where that is cut.
    fn tip_of(&self, at: usize, r: Rect, scale: f64) -> Option<&str> {
        let row = self.rows.get(at)?;
        let cut = (Style::Entry.wide(row.label()) * scale).ceil() as i32 > self.name_at(row, r, scale).width;
        (cut || row.path != row.label()).then_some(row.path.as_str())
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
            return f.draw(view, &layout, &mut p, theme);
        }
        let folder = self
            .catalog
            .as_ref()
            .map(|c| c.root.as_str())
            .or_else(|| self.source.as_ref().map(|s| s.at.folder.as_str()));
        let name = folder
            .and_then(|f| Path::new(f).file_name()?.to_str())
            .unwrap_or("Files");
        p.text(layout.title, name, Style::Heading, Align::Start, c.label);
        // The window's one empty state: red only where the folder could not
        // be read.
        if self.rows.is_empty() && self.manage.naming_at(0).is_none() {
            let (icon, label, failed) = if let Some(error) = self.error {
                (Icon::Problem, error.unlisted(), true)
            } else if self.pending.is_some() {
                (Icon::Folder, "Loading files…", false)
            } else if self.source.is_none() {
                (Icon::Prompt, "Select a Terminal to see its files.", false)
            } else {
                (Icon::Folder, "No files in this folder.", false)
            };
            let again = failed.then(|| (TRY_AGAIN, crate::app::look::State::hover(self.hover == Some(Action::Again))));
            crate::app::look::empty(&mut p, empty_room(layout.list, scale), icon, label, failed, again, theme);
        }
        // Folders with a change inside get a dot, as the letters of a file.
        let mut changed: HashSet<&str> = HashSet::new();
        for path in self.badges.keys() {
            for (i, _) in path.match_indices('/') {
                changed.insert(&path[..i]);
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
                    let badge = self.badges.get(&row.path);
                    if row.folder && changed.contains(row.path.as_str()) && !self.expanded.contains(&row.path) {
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
                        row.label(),
                        Style::Entry,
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
                self.explorer.sync(bar, &self.connection, view);
                let temp = bar.files_in_front().and_then(|at| Some((at.terminal, bar.workspace_in_front().filter(|ws| ws.temp)?.folder.as_str())));
                if self.explorer.show_temp_folder(view, temp, panel, self.glyphs.scale) {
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
        // Changes to notes that wait for a lock go at a later turn: the
        // window comes back for them while nothing else wakes it.
        if crate::app::line_notes::waiting_to_save() {
            crate::app::line_notes::save_waiting();
            view.waker().wake_after(std::time::Duration::from_millis(300));
        }
        let keys = self.panel_has_keys();
        let looks = keeps_up && self.changes.is_none();
        if let Some(file) = &mut self.files {
            file.panel_focus = keys;
            file.watch(view, looks);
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
            tree.offset = (tree.offset - delta).clamp(0., tree.rows.len().saturating_sub(layout.count()) as f64);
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
                view.tool_tip(at.and_then(|(a, r)| match a {
                    Action::More => Some("More"),
                    Action::Row(i) => tree.tip_of(i, r, self.glyphs.scale),
                    _ => None,
                }));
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
                        self.open_file(view, id, path, 1);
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
                    Action::Again if tree.pending.is_none() => tree.load(view.waker(), false),
                    Action::Again => {}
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
                                self.open_file(view, id, path, 1);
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
            for row in &self.rows[a.min(b)..=a.max(b)] {
                self.selected.insert(row.path.clone());
            }
        } else if !self.selected.remove(path) {
            self.selected.insert(path.to_owned());
            self.anchor = Some(path.to_owned());
        }
        self.cursor = Some(path.to_owned());
    }

    /// What is chosen, top first, with what is inside a folder chosen
    /// too left out: it goes with its folder.
    fn chosen(&self) -> Vec<String> {
        let mut paths: Vec<String> = self.selected.iter().cloned().collect();
        if paths.is_empty()
            && let Some(cursor) = &self.cursor
        {
            paths.push(cursor.clone());
        }
        let all = paths.clone();
        paths.retain(|p| !all.iter().any(|q| p.starts_with(&format!("{q}/"))));
        paths
    }
}
