//! What the tree does to files: a name written in place for a new file or
//! folder and for a rename, Duplicate, Move to Trash, a move by dragging,
//! and Undo of each. Every one goes to the Core of the computer the folder
//! is on, with the key of the project it was chosen in; what is there is
//! never replaced, and what goes to the trash can be put back.
use super::roots::path_in;
use super::*;
use crate::app::{projects::way, text_field::TextField};
use crate::review::files::{Answer, wide};

/// How many steps Undo goes back.
const STEPS: usize = 20;
/// How long the bar under the tree says what was done.
const TOLD: Duration = Duration::from_secs(8);

/// A name being written in place.
pub(super) struct Naming {
    /// The folder it goes in ("" at the top), and the item renamed.
    parent: String,
    original: Option<String>,
    folder: bool,
    field: TextField,
    row: Option<usize>,
}

/// What was done, and so how to undo it.
#[derive(Clone, Debug)]
enum Done {
    Made(String),
    Moved(String, String),
    Copied(String),
    Trashed(String, String),
}

impl Done {
    /// The act that undoes it.
    fn undo(&self) -> Act {
        match self {
            Done::Made(path) | Done::Copied(path) => Act::Trash { path: path.clone() },
            Done::Moved(from, to) => Act::Move { from: to.clone(), to: from.clone() },
            Done::Trashed(path, place) => Act::Restore { from: place.clone(), to: path.clone() },
        }
    }

    fn path(&self) -> &str {
        match self {
            Done::Made(path) | Done::Copied(path) | Done::Moved(path, _) | Done::Trashed(path, _) => path,
        }
    }
}

/// The path in the tree that something is done to.
fn done_to(act: &Act) -> &str {
    match act {
        Act::Make { path, .. } | Act::Duplicate { path } | Act::Trash { path } | Act::Move { from: path, .. } | Act::Restore { to: path, .. } => path,
        _ => "",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    New(bool),
    Rename,
    Move,
    Duplicate,
    Trash,
    Undo,
}

struct Work {
    source: Source,
    op: Op,
    /// By the paths in the tree, and how each was asked of its computer.
    acts: Vec<Act>,
    sent: Vec<Sent>,
    /// The tree's folders as it was asked, by which a file that is open goes
    /// on in another of them.
    folders: Vec<(sidebar::Stand, Arc<Catalog>)>,
    reply: mpsc::Receiver<Vec<files::Result<Answer>>>,
}

/// What was asked of a file: by its path in one of the tree's folders, by the
/// id of that, and the place its paths are from.
#[derive(Debug, PartialEq)]
pub(super) struct Sent {
    pub(super) id: String,
    pub(super) top: String,
    pub(super) act: Act,
    /// The repository a file was moved into from that folder around it, or
    /// back out of.
    pub(super) with: Option<String>,
}

struct Told {
    words: String,
    undo: bool,
    at: Instant,
}

/// A press on rows that may become a drag.
struct Drag {
    from: (f64, f64),
    paths: Vec<String>,
    going: bool,
    /// The folder it would go in, "" for the top, and since when.
    target: Option<String>,
    since: Instant,
}

#[derive(Default)]
pub(super) struct Manage {
    naming: Option<Naming>,
    work: Option<Work>,
    undo: Vec<(Source, Vec<Done>)>,
    told: Option<Told>,
    drag: Option<Drag>,
    /// What was moved or made last, to choose when the list comes.
    choose: Vec<String>,
    /// A new file (false) or folder (true) to name once the files there are
    /// read: in a folder, or where the choice is, as from the menu bar.
    wanted: Option<(bool, Option<String>)>,
}

impl Manage {
    pub(super) fn busy(&self) -> bool {
        self.work.is_some() || self.naming.is_some() || self.drag.as_ref().is_some_and(|d| d.going)
    }
    pub(super) fn naming(&self) -> bool {
        self.naming.is_some()
    }
    pub(super) fn dragging(&self) -> bool {
        self.drag.as_ref().is_some_and(|d| d.going)
    }
    /// The folder a drag would drop in, where it is a row.
    pub(super) fn target(&self) -> Option<&str> {
        self.drag.as_ref().filter(|d| d.going)?.target.as_deref().filter(|t| !t.is_empty())
    }
    pub(super) fn moving(&self, path: &str) -> bool {
        self.drag.as_ref().is_some_and(|d| d.going && d.paths.iter().any(|p| p == path))
            || self.work.as_ref().is_some_and(|w| w.op != Op::Undo && w.acts.iter().any(|a| matches!(a, Act::Move { from, .. } | Act::Trash { path: from } if from == path)))
    }
    pub(super) fn naming_at(&self, row: usize) -> Option<&TextField> {
        self.naming.as_ref().filter(|n| n.row == Some(row)).map(|n| &n.field)
    }
    pub(super) fn told(&self) -> Option<bool> {
        self.told.as_ref().map(|t| t.undo)
    }
    pub(super) fn words(&self) -> Option<&str> {
        self.told.as_ref().map(|t| t.words.as_str())
    }
    /// Says `words` in the bar under the tree.
    pub(super) fn tell(&mut self, words: String) {
        self.told = Some(Told { words, undo: false, at: Instant::now() });
    }
    pub(super) fn dismiss(&mut self) {
        self.told = None;
    }
    /// The files at these paths are others now: what was begun with them, and
    /// the way back from what was done to them, go.
    pub(super) fn let_go(&mut self, there: impl Fn(&str) -> bool) {
        self.naming = self.naming.take().filter(|naming| !there(naming.original.as_ref().unwrap_or(&naming.parent)));
        self.drag = self.drag.take().filter(|drag| !drag.paths.iter().any(|path| there(path)));
        self.work = self.work.take().filter(|work| !work.acts.iter().any(|act| there(done_to(act))));
        self.undo.retain(|(_, done)| !done.iter().any(|done| there(done.path())));
        self.choose.retain(|path| !there(path));
    }
    pub(super) fn can_undo(&self, source: &Source) -> bool {
        self.undo.iter().any(|(s, _)| s.same_folder(&source.computer, &source.at.folder))
    }
    /// The press ended without carrying anything.
    pub(super) fn release(&mut self) {
        self.drag = None;
    }
    pub(super) fn press(&mut self, x: f64, y: f64, _row: usize) {
        self.drag = Some(Drag { from: (x, y), paths: vec![], going: false, target: None, since: Instant::now() });
    }

    /// The row of a name being written: in place of the item renamed, or
    /// first in its folder for a new one. `top` is the one of the tree's
    /// folders whose files stand at its top.
    pub(super) fn place(&mut self, rows: &mut Vec<Row>, top: usize) {
        let Some(naming) = &mut self.naming else { return };
        naming.row = None;
        if let Some(original) = &naming.original {
            naming.row = rows.iter().position(|r| &r.path == original);
            return;
        }
        let (at, root, depth) = if naming.parent.is_empty() {
            (rows.iter().position(|r| r.root == top).unwrap_or(rows.len()), top, 0)
        } else {
            match rows.iter().position(|r| r.path == naming.parent) {
                Some(i) => (i + 1, rows[i].root, rows[i].depth + 1),
                None => return,
            }
        };
        rows.insert(at, Row { path: String::new(), root, depth, folder: naming.folder, lazy: false, ignored: false });
        naming.row = Some(at);
    }

    pub(super) fn draw_told(&self, p: &mut Paint<'_, '_>, bar: Rect, undo: Option<Rect>, over: bool, theme: &Theme) {
        let Some(told) = &self.told else { return };
        // The window's toast, its Undo at its end.
        let toast = crate::app::look::Toast { icon: None, words: &told.words, action: undo.map(|_| "Undo") };
        crate::app::look::toast(p, bar, &toast, over, theme);
    }
}

/// The field of a name written in place.
pub(super) fn draw_name(view: View, field: &TextField, p: &mut Paint<'_, '_>, r: Rect, theme: &Theme) {
    let r = p.inset(r, 0., 2.);
    p.fill(r, 4., tint(theme.chrome.card, 255));
    card::ring(p, r, 4., theme);
    if let Some(caret) = field.paint(p, theme, p.inset(r, 5., 0.), true, "Name") {
        view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width as usize, caret.height as usize);
    }
}

/// "a.txt", or "3 items".
fn items(paths: &[String]) -> String {
    match paths {
        [one] => format!("“{}”", one.rsplit('/').next().unwrap_or(one)),
        _ => format!("{} items", paths.len()),
    }
}

/// What an issue of a file operation says, short.
fn failed(issue: Issue, name: &str) -> String {
    match issue {
        Issue::Exists => format!("{name} is already there. Nothing was replaced."),
        Issue::Gone => format!("{name} is no longer there."),
        Issue::NoTrash => format!("{name} can’t go to the trash there, so it stays."),
        Issue::Inside => "A folder can’t go into itself.".into(),
        Issue::Changed => "The folder changed. Try again.".into(),
        Issue::Update => "That computer needs Moonship 0.29 for this.".into(),
        Issue::Offline => "That computer can’t be reached.".into(),
        issue => format!("{name}: {}", issue.short()),
    }
}

impl Viewer {
    /// The folder a new item goes in: the folder chosen, or the folder of
    /// the file chosen, or the top.
    fn place_for_new(&self) -> String {
        let tree = &self.explorer;
        match tree.cursor.as_ref().and_then(|cursor| tree.rows.iter().find(|r| &r.path == cursor)) {
            Some(row) if row.folder => row.path.clone(),
            Some(row) => parent_of(&row.path).to_owned(),
            None => tree.top(),
        }
    }

    /// A name to write in place: for a new file or folder in `parent`, or
    /// for the item renamed.
    pub(super) fn start_name(&mut self, view: View, parent: Option<String>, folder: bool, rename: Option<String>) {
        if self.explorer.manage.work.is_some() || rename.as_ref().is_some_and(|path| self.explorer.heads(path)) {
            return;
        }
        let parent = match &rename {
            Some(path) => parent_of(path).to_owned(),
            None => parent.unwrap_or_else(|| self.place_for_new()),
        };
        let tree = &mut self.explorer;
        match tree.within(&parent).and_then(|(at, _)| tree.roots[at].makes()) {
            Some(true) => {}
            // What is in a repository that was folded is read first.
            None if rename.is_none() => {
                tree.manage.wanted = Some((folder, Some(parent)));
                return view.request_frame();
            }
            _ => return,
        }
        if !parent.is_empty() && !tree.expanded.contains(&parent) {
            tree.toggle(view, &parent.clone(), Some(true));
        }
        let mut field = TextField::new(rename.as_deref().map(|p| p.rsplit('/').next().unwrap_or(p)).unwrap_or_default().to_owned(), false);
        if let Some(path) = &rename {
            // The name chosen, without what it ends in, as Finder does.
            let name = path.rsplit('/').next().unwrap_or(path);
            let end = name.rfind('.').filter(|&dot| dot > 0 && !folder).unwrap_or(name.len());
            field.set_cursor(0, false);
            field.set_cursor(end, true);
        }
        tree.manage.naming = Some(Naming { parent, original: rename, folder, field, row: None });
        tree.focused = true;
        tree.filter = None;
        tree.rebuild();
        if let Some(i) = tree.manage.naming.as_ref().and_then(|n| n.row)
            && let Some(panel) = self.bar.as_ref().and_then(Bar::panel_area)
        {
            let l = Layout::new(panel, self.glyphs.scale, &self.explorer);
            let tree = &mut self.explorer;
            tree.offset = crate::between(tree.offset, (i + 1).saturating_sub(l.count().max(1)) as f64, i as f64);
        }
        view.request_frame();
    }

    /// What was written as a name is made, or given; an empty one, or the
    /// same, is nothing.
    pub(super) fn commit_name(&mut self, view: View) {
        let Some(naming) = self.explorer.manage.naming.take() else { return };
        self.explorer.rebuild();
        let name = naming.field.value.trim_end_matches(['\n', '\r']).to_owned();
        if name.trim().is_empty() || naming.original.as_deref().is_some_and(|o| o.rsplit('/').next() == Some(name.as_str())) {
            view.request_frame();
            return;
        }
        let path = if naming.parent.is_empty() { name.clone() } else { format!("{}/{name}", naming.parent) };
        let inside = self.explorer.within(&path).is_some_and(|(_, inner)| wide(inner));
        let bad = name.starts_with('/') || name.ends_with('/') || naming.original.is_some() && name.contains('/') || !inside;
        if bad {
            self.explorer.manage.told = Some(Told { words: format!("“{name}” can’t be a name here."), undo: false, at: Instant::now() });
            view.request_frame();
            return;
        }
        match naming.original {
            Some(from) => self.run_acts(view, Op::Rename, vec![Act::Move { from, to: path }]),
            None => self.run_acts(view, Op::New(naming.folder), vec![Act::Make { path, folder: naming.folder }]),
        };
    }

    /// Chosen items go to the trash of the computer they are on.
    pub(super) fn trash_chosen(&mut self, view: View) {
        let paths = self.explorer.chosen();
        self.run_acts(view, Op::Trash, paths.into_iter().map(|path| Act::Trash { path }).collect());
    }

    pub(super) fn duplicate_chosen(&mut self, view: View) {
        let paths = self.explorer.chosen();
        self.run_acts(view, Op::Duplicate, paths.into_iter().map(|path| Act::Duplicate { path }).collect());
    }

    /// The chosen items' paths, one a line: from the root of their computer,
    /// or as they are typed in the folder an agent starts in, of a file of
    /// another repository "../server/draw.rs". A repository has only that of
    /// its folder.
    pub(super) fn copy_chosen(&mut self, view: View, relative: bool) {
        let tree = &self.explorer;
        let paths = tree.chosen();
        if paths.is_empty() {
            return;
        }
        let relative = relative && !paths.iter().any(|path| tree.heads(path));
        let copied = |path: &String| {
            let (at, inner) = tree.within(path)?;
            let root = &tree.roots[at];
            let top = match &tree.source {
                Some(source) if relative && tree.several() => way(&source.at.folder, &root.source.at.folder),
                _ if relative => String::new(),
                _ => root.top().trim_end_matches('/').to_owned(),
            };
            Some(if top.is_empty() { inner.to_owned() } else if inner.is_empty() { top } else { format!("{top}/{inner}") })
        };
        let text = paths.iter().filter_map(copied).collect::<Vec<_>>().join("\n");
        let _ = view.set_pasteboard_text(&text);
        let words = if relative { "Relative path copied" } else { "Path copied" };
        let words = if paths.len() > 1 { format!("{} paths copied", paths.len()) } else { words.to_owned() };
        self.explorer.manage.told = Some(Told { words, undo: false, at: Instant::now() });
        view.request_frame();
    }

    /// The last thing done in the tree here is undone.
    pub(super) fn undo_in_tree(&mut self, view: View) {
        let tree = &mut self.explorer;
        let Some(source) = tree.source.clone() else { return };
        if tree.manage.work.is_some() {
            return;
        }
        let Some(i) = tree.manage.undo.iter().rposition(|(s, _)| s.same_folder(&source.computer, &source.at.folder)) else {
            tree.manage.told = Some(Told { words: "Nothing to undo".into(), undo: false, at: Instant::now() });
            view.request_frame();
            return;
        };
        let acts = tree.manage.undo[i].1.iter().rev().map(Done::undo).collect();
        if self.run_acts(view, Op::Undo, acts) {
            self.explorer.manage.undo.remove(i);
        }
    }

    /// Has the computer do something to files of the tree: whether it was
    /// asked to.
    fn run_acts(&mut self, view: View, op: Op, acts: Vec<Act>) -> bool {
        let tree = &mut self.explorer;
        let Some(source) = tree.source.clone().filter(|_| !acts.is_empty() && tree.manage.work.is_none()) else { return false };
        // A repository itself is not one of its files.
        if acts.iter().any(|act| tree.heads(done_to(act))) {
            return false;
        }
        let Some((calls, sent)) = acts.iter().map(|act| tree.sent(act)).collect::<Option<(Vec<Call>, Vec<Sent>)>>() else {
            // Another branch of it is just being read.
            if tree.several() {
                tree.manage.tell(failed(Issue::Changed, ""));
                view.request_frame();
            }
            return false;
        };
        let computer = source.computer.clone();
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let spawned = std::thread::Builder::new().name("file-manage".into()).spawn(move || {
            let mut answers = vec![];
            for call in calls {
                answers.push(computer.stream(false).map_err(|_| Issue::Offline).and_then(|s| files::run(s, computer.remote(), call)));
            }
            if tx.send(answers).is_ok() {
                waker.wake();
            }
        });
        let went = spawned.is_ok();
        if went {
            let folders = tree.roots.iter().filter_map(|root| Some((root.source.at.clone(), root.catalog.clone()?))).collect();
            tree.manage.work = Some(Work { source, op, acts, sent, folders, reply: rx });
            tree.manage.told = None;
        }
        view.request_frame();
        went
    }

    /// What was done comes back: it shows, is said, and can be undone.
    /// File ▸ New File… and New Folder…, View ▸ Show Hidden Files and
    /// Collapse All Folders: in the tree of the workspace in front, which
    /// shows for them.
    pub(in crate::app::window) fn tree_command(&mut self, view: View, command: crate::app::menus::Command) {
        use crate::app::menus::Command;
        if self.bar.as_ref().is_none_or(|bar| bar.panel != sidebar::Panel::Files || bar.panel_area().is_none()) {
            self.show_panel(view, sidebar::Panel::Files);
        }
        match command {
            Command::NewFile | Command::NewFolder => {
                self.explorer.manage.wanted = Some((command == Command::NewFolder, None));
                self.explorer.focused = true;
            }
            Command::ShowHiddenFiles => {
                let hidden = !self.explorer.hidden;
                self.explorer.show_hidden(view, hidden);
            }
            Command::CollapseFolders => self.explorer.collapse_all(),
            _ => {}
        }
        view.request_frame();
    }

    pub(super) fn tend_tree(&mut self, view: View) {
        // A new item asked for, as from the menu bar, once the files there are
        // read; a tree of an older computer makes none, and says so.
        if let Some((folder, place)) = self.explorer.manage.wanted.take() {
            let place = place.unwrap_or_else(|| self.place_for_new());
            let tree = &mut self.explorer;
            let there = tree.within(&place).map(|(at, _)| &tree.roots[at]);
            match there.map(|root| (root.makes().filter(|_| root.pending.is_none()), root)) {
                Some((Some(true), _)) => self.start_name(view, Some(place), folder, None),
                Some((Some(false), _)) => {
                    tree.manage.told = Some(Told { words: "Files are made here once that computer has Moonship 0.29.".into(), undo: false, at: Instant::now() });
                }
                // The bar says of a repository why it cannot be read.
                Some((None, root)) if root.missing || !root.id.is_empty() && root.error.is_some() => {
                    let id = root.id.clone();
                    tree.toggle(view, &id, Some(true));
                }
                there => {
                    let folded = there.map(|(_, root)| root).filter(|root| !tree.opened(root)).map(|root| root.id.clone());
                    if let Some(id) = folded {
                        tree.toggle(view, &id, Some(true));
                        view.waker().wake();
                    }
                    let known = !tree.roots.is_empty();
                    tree.manage.wanted = Some((folder, known.then_some(place)));
                }
            }
        }
        let tree = &mut self.explorer;
        if tree.manage.told.as_ref().is_some_and(|t| t.at.elapsed() >= TOLD) {
            tree.manage.told = None;
            view.request_frame();
        } else if let Some(t) = &tree.manage.told {
            view.waker().wake_after(TOLD.saturating_sub(t.at.elapsed()) + Duration::from_millis(20));
        }
        if let Some(drag) = &tree.manage.drag
            && drag.going
            && let Some(target) = drag.target.clone().filter(|t| !t.is_empty() && !tree.expanded.contains(t))
        {
            // A folder held over opens, as Finder's springs open.
            if drag.since.elapsed() >= Duration::from_millis(700) {
                tree.toggle(view, &target, Some(true));
                view.request_frame();
            } else {
                view.waker().wake_after(Duration::from_millis(720).saturating_sub(drag.since.elapsed()));
            }
        }
        let Some(work) = &tree.manage.work else { return };
        let answers = match work.reply.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Ok(answers) => answers,
            Err(_) => vec![Err(Issue::Unknown); work.acts.len()],
        };
        let Some(work) = tree.manage.work.take() else { return };
        let here = tree.source.as_ref().is_some_and(|s| s.same_folder(&work.source.computer, &work.source.at.folder));
        let mut done = vec![];
        let mut first_issue = None;
        let mut moved = vec![];
        for ((act, sent), answer) in work.acts.iter().zip(&work.sent).zip(answers) {
            match (act, answer) {
                (Act::Make { path, .. }, Ok(Answer::Made(_))) => done.push(Done::Made(path.clone())),
                (Act::Move { from, to }, Ok(Answer::Made(_))) => {
                    done.push(Done::Moved(from.clone(), to.clone()));
                    moved.push((from.clone(), to.clone(), sent));
                }
                (Act::Duplicate { .. }, Ok(Answer::Made(copy))) => done.push(Done::Copied(path_in(&sent.id, &copy))),
                (Act::Trash { path }, Ok(Answer::Trashed(place))) => done.push(Done::Trashed(path.clone(), place)),
                (Act::Restore { to, .. }, Ok(Answer::Made(_))) => done.push(Done::Made(to.clone())),
                (act, Ok(_)) => first_issue = first_issue.or(Some((act.clone(), Issue::Unknown))),
                (act, Err(issue)) => first_issue = first_issue.or(Some((act.clone(), issue))),
            }
        }
        let paths: Vec<String> = work.acts.iter().map(|act| done_to(act).to_owned()).collect();
        let remote = work.source.computer.remote().then(|| work.source.computer.name().to_owned());
        let words = match (&first_issue, work.op) {
            (Some((act, issue)), _) => {
                let name = match act {
                    Act::Make { path, .. } | Act::Duplicate { path } | Act::Trash { path } | Act::Move { to: path, .. } | Act::Restore { to: path, .. } => {
                        format!("“{}”", path.rsplit('/').next().unwrap_or(path))
                    }
                    _ => "It".into(),
                };
                let mut words = failed(*issue, &name);
                if !done.is_empty() {
                    words = format!("{} of {} done. {words}", done.len(), work.acts.len());
                }
                Some(words)
            }
            (None, Op::Trash) => Some(match remote {
                Some(name) => format!("{} moved to the Trash on {name}", items(&paths)),
                None => format!("{} moved to the Trash", items(&paths)),
            }),
            (None, Op::Move) => {
                let to = work.acts.first().and_then(|a| if let Act::Move { to, .. } = a { Some(parent_of(to).to_owned()) } else { None }).unwrap_or_default();
                let place = if to.is_empty() { "the top".to_owned() } else { format!("“{}”", last(&tree.told_path(&to))) };
                Some(format!("{} moved to {place}", items(&paths)))
            }
            (None, Op::Duplicate) => Some(format!("{} duplicated", items(&paths))),
            (None, Op::Undo) => Some(match work.acts.first() {
                Some(Act::Restore { .. }) => format!("{} put back", items(&paths)),
                Some(Act::Move { .. }) => format!("{} moved back", items(&paths)),
                _ => format!("{} moved to the Trash", items(&paths)),
            }),
            (None, Op::New(_) | Op::Rename) => None,
        };
        // What went to the Trash to a place not told is in the Trash, and
        // is put back from there.
        let undoable: Vec<Done> = done.iter().filter(|d| !matches!(d, Done::Trashed(_, place) if place.is_empty())).cloned().collect();
        let undo = !undoable.is_empty() && work.op != Op::Undo;
        tree.manage.told = words.map(|words| Told { words, undo: undo && first_issue.is_none() && undoable.len() == done.len(), at: Instant::now() });
        if undo {
            tree.manage.undo.push((work.source.clone(), undoable));
            if tree.manage.undo.len() > STEPS {
                tree.manage.undo.remove(0);
            }
        }
        let route = work.source.computer.clone();
        for (.., sent) in &moved {
            if let Act::Move { from, to } = &sent.act {
                self.files_moved(view, &route, &sent.top, [from, to], &work.folders);
            }
        }
        let tree = &mut self.explorer;
        if !here {
            view.request_frame();
            return;
        }
        // What was made, moved or copied is chosen once the list has it.
        tree.manage.choose = done.iter().filter_map(|d| match d {
            Done::Made(p) | Done::Copied(p) | Done::Moved(_, p) => Some(p.clone()),
            Done::Trashed(..) => None,
        }).collect();
        for (from, to, ..) in &moved {
            if tree.expanded.remove(from) {
                tree.expanded.insert(to.clone());
            }
            for open in tree.expanded.clone() {
                if let Some(rest) = open.strip_prefix(&format!("{from}/")) {
                    tree.expanded.remove(&open);
                    tree.expanded.insert(format!("{to}/{rest}"));
                }
            }
        }
        for path in &tree.manage.choose {
            for (i, _) in path.match_indices('/') {
                tree.expanded.insert(path[..i].to_owned());
            }
        }
        // What it was done in is listed again.
        let hidden = tree.hidden;
        for root in tree.roots.iter_mut().filter(|root| work.sent.iter().any(|sent| sent.id == root.id || sent.with.as_ref() == Some(&root.id))) {
            root.pending = None;
            root.load(view.waker(), hidden, true, None);
        }
        let listed = |path: &str| tree.within(path).is_some_and(|(at, inner)| !inner.is_empty() && tree.roots[at].folders.contains_key(inner));
        let parent = tree.manage.choose.first().map(|p| parent_of(p).to_owned());
        let again: Vec<String> = tree.expanded.iter().cloned().chain(parent).filter(|path| listed(path)).collect();
        for path in again {
            tree.list_folder(view.waker(), &path);
        }
        let new_file = matches!(work.op, Op::New(false)) && first_issue.is_none();
        let made = tree.manage.choose.first().cloned();
        let terminal = work.source.at.terminal;
        if new_file && let Some(path) = made {
            self.open_in_tree(view, terminal, &path, 1);
        }
        view.request_frame();
    }

    /// The keys, while the tree has them.
    pub(super) fn tree_keys(&mut self, view: View, event: &Event, panel: Rect) -> bool {
        if self.explorer.manage.naming() {
            return self.name_keys(view, event);
        }
        if !self.explorer.focused || self.explorer.filter.is_some() {
            return false;
        }
        // Typing finds in the tree, and so does what is pasted: from the
        // first of the keys that make a letter on.
        let types = match event {
            Event::Text(text) | Event::Paste(text) | Event::Marked { text, .. } => !text.trim().is_empty(),
            Event::Key(k) => k.kind == Some(KeyKind::Down) && crate::app::text_keys::types(k),
            _ => false,
        };
        if types {
            self.find_in_tree(view, None);
            self.tree_search_input(view, event);
            return true;
        }
        let l = Layout::new(panel, self.glyphs.scale, &self.explorer);
        match event {
            Event::Text(_) | Event::Paste(_) => true,
            Event::Copy => {
                self.copy_chosen(view, true);
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.private_pasteboard_text().unwrap_or_default());
                }
                true
            }
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::Find) => {
                    self.find_in_tree(view, None);
                    true
                }
                Some(Command::SelectAll) => {
                    let tree = &mut self.explorer;
                    tree.selected = if tree.rows.is_empty() { BTreeSet::new() } else { tree.between(0, tree.rows.len() - 1).into_iter().collect() };
                    view.request_frame();
                    true
                }
                _ => {
                    self.explorer.focused = false;
                    false
                }
            },
            Event::Key(k) if k.kind == Some(KeyKind::Down) && !k.composing => self.tree_key(view, k, &l),
            Event::Key(_) => true,
            _ => false,
        }
    }

    fn tree_key(&mut self, view: View, k: &desktop::window::Key, l: &Layout) -> bool {
        let k = &*crate::app::text_keys::plain(k, false);
        let command = k.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && k.modifiers & modifiers::CONTROL != 0;
        let shift = k.modifiers & modifiers::SHIFT != 0;
        let option = k.modifiers & modifiers::OPTION != 0;
        let base = k.base.to_lowercase();
        let tree = &mut self.explorer;
        let at = tree.cursor.as_ref().and_then(|c| tree.rows.iter().position(|r| &r.path == c));
        let page = l.count().max(1);
        let go = |tree: &mut Explorer, i: usize, view: View| {
            let Some(row) = tree.rows.get(i.min(tree.rows.len().saturating_sub(1))) else { return };
            let path = row.path.clone();
            if shift {
                tree.cursor = Some(path.clone());
                if let Some(anchor) = tree.anchor.clone()
                    && let (Some(a), Some(b)) = (tree.rows.iter().position(|r| r.path == anchor), tree.rows.iter().position(|r| r.path == path))
                {
                    tree.selected = tree.between(a, b).into_iter().collect();
                }
            } else {
                tree.select_only(&path);
            }
            let i = tree.rows.iter().position(|r| r.path == path).unwrap_or(0);
            tree.offset = crate::between(tree.offset, (i + 1).saturating_sub(page) as f64, i as f64);
            view.request_frame();
        };
        match k.code {
            // Up and down, to the ends with Command, a page at a time.
            0x7e if command => {
                if let Some(parent) = tree.cursor.as_deref().map(parent_of).filter(|p| !p.is_empty()).map(str::to_owned) {
                    tree.select_only(&parent);
                    view.request_frame();
                }
            }
            0x7d if command => return self.open_chosen(view, false),
            0x7e => go(tree, at.map_or(0, |i| i.saturating_sub(1)), view),
            0x7d => go(tree, at.map_or(0, |i| i + 1), view),
            0x73 => go(tree, 0, view),
            0x77 => go(tree, tree.rows.len().saturating_sub(1), view),
            0x74 => go(tree, at.unwrap_or(0).saturating_sub(page), view),
            0x79 => go(tree, at.unwrap_or(0) + page, view),
            // Left closes a folder or goes to the one it is in; right
            // opens it, or goes into it.
            0x7b => {
                let Some(row) = at.and_then(|i| tree.rows.get(i)).cloned() else { return true };
                if row.folder && tree.expanded.contains(&row.path) {
                    tree.toggle(view, &row.path, Some(false));
                } else if let Some(i) = tree.rows.iter().position(|r| r.path == parent_of(&row.path)) {
                    go(tree, i, view);
                }
                view.request_frame();
            }
            0x7c => {
                let Some(i) = at else { return true };
                let Some(row) = tree.rows.get(i).cloned() else { return true };
                if row.folder && !tree.expanded.contains(&row.path) {
                    tree.toggle(view, &row.path, Some(true));
                } else if row.folder && tree.rows.get(i + 1).is_some_and(|r| r.depth > row.depth) {
                    go(tree, i + 1, view);
                }
                view.request_frame();
            }
            // Return renames, as in Finder; Space opens. A repository has no
            // other name here.
            0x24 | 0x4c if !command && tree.cursor.as_ref().is_some_and(|path| tree.heads(path)) => return self.open_chosen(view, true),
            0x24 | 0x4c if !command => {
                if let Some(path) = tree.cursor.clone() {
                    let folder = tree.rows.iter().any(|r| r.path == path && r.folder);
                    self.start_name(view, None, folder, Some(path));
                }
            }
            0x31 => return self.open_chosen(view, true),
            0x78 if cfg!(target_os = "linux") => {
                if let Some(path) = tree.cursor.clone() {
                    let folder = tree.rows.iter().any(|r| r.path == path && r.folder);
                    self.start_name(view, None, folder, Some(path));
                }
            }
            0x33 if command => self.trash_chosen(view),
            0x75 if cfg!(target_os = "linux") && !command => self.trash_chosen(view),
            0x35 => {
                if tree.selected.len() > 1
                    && let Some(cursor) = tree.cursor.clone()
                {
                    tree.select_only(&cursor);
                } else {
                    tree.focused = false;
                }
                view.request_frame();
            }
            _ if command && option && base == "c" => self.copy_chosen(view, shift),
            _ if command && shift && (base == "." || k.characters == "." || k.shifted == ">") => {
                let hidden = !tree.hidden;
                tree.show_hidden(view, hidden);
                tree.manage.told = Some(Told { words: if hidden { "Hidden files show".into() } else { "Hidden files hidden".into() }, undo: false, at: Instant::now() });
                view.request_frame();
            }
            _ if command && base == "z" && !shift => self.undo_in_tree(view),
            // Duplicate on Linux alone: ⌘D is Split Right's on a Mac,
            // whose menus have it first.
            _ if cfg!(target_os = "linux") && command && base == "d" => self.duplicate_chosen(view),
            // Other keys with Command are the menus'.
            _ if command || k.modifiers & modifiers::CONTROL != 0 => {
                self.explorer.focused = false;
                return false;
            }
            _ => {}
        }
        true
    }

    /// Opens the file chosen, the keys staying in the tree with Space; a
    /// folder opens or closes.
    fn open_chosen(&mut self, view: View, keep: bool) -> bool {
        let tree = &mut self.explorer;
        let Some(row) = tree.cursor.as_ref().and_then(|c| tree.rows.iter().find(|r| &r.path == c)).cloned() else { return true };
        if row.folder {
            tree.toggle(view, &row.path, None);
        } else if let Some(id) = tree.source.as_ref().map(|s| s.at.terminal) {
            tree.focused = keep;
            self.open_in_tree(view, id, &row.path, 1);
        }
        view.request_frame();
        true
    }

    fn name_keys(&mut self, view: View, event: &Event) -> bool {
        let Some(naming) = &mut self.explorer.manage.naming else { return false };
        match event {
            Event::Text(t) | Event::Paste(t) => {
                naming.field.insert(t, matches!(event, Event::Paste(_)));
            }
            Event::Marked { text, selected } => {
                naming.field.composing = text.clone();
                naming.field.composing_cursor = *selected;
            }
            Event::Key(k) if k.kind == Some(KeyKind::Down) => match k.code {
                0x24 | 0x4c if !k.composing => self.commit_name(view),
                0x35 if !k.composing => {
                    self.explorer.manage.naming = None;
                    self.explorer.rebuild();
                }
                _ => {
                    naming.field.edit_key(view, k);
                }
            },
            Event::Key(_) => {}
            Event::Copy => {
                if let Some(s) = naming.field.selected_text() {
                    let _ = view.set_pasteboard_text(s);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.private_pasteboard_text().unwrap_or_default());
                }
            }
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::SelectAll) => naming.field.select_all(),
                _ => {
                    self.commit_name(view);
                    return false;
                }
            },
            Event::Focus(false) => {
                self.commit_name(view);
                return false;
            }
            _ => return false,
        }
        view.request_frame();
        true
    }

    /// A press on the field of a name moves in it; one elsewhere in the
    /// tree keeps the name.
    pub(super) fn name_mouse(&mut self, view: View, m: &desktop::window::Mouse, l: &Layout) -> bool {
        let scale = self.glyphs.scale;
        let tree = &mut self.explorer;
        let Some(row) = tree.manage.naming.as_ref().and_then(|n| n.row) else { return false };
        let Some(r) = l.row(tree, row) else {
            if m.kind == MouseKind::Down {
                self.commit_name(view);
            }
            return false;
        };
        let Some(naming) = &mut tree.manage.naming else { return false };
        let px = |n: f64| (n * scale).round() as i32;
        let offset = (px(13.) * tree.rows.get(row).map_or(0, |r| r.depth) as i32).min(r.width / 2);
        let field = Rect { x: r.x + offset + px(45.), width: r.width - offset - px(52.), ..r };
        match m.kind {
            MouseKind::Down if r.contains(m.x, m.y) => {
                naming.field.locate(m.x, field, scale, m.modifiers & modifiers::SHIFT != 0, m.clicks);
                naming.field.dragging = true;
            }
            MouseKind::Dragged if naming.field.dragging => naming.field.locate(m.x, field, scale, true, 1),
            MouseKind::Up if naming.field.dragging => naming.field.dragging = false,
            MouseKind::Down => {
                self.commit_name(view);
                return false;
            }
            _ => return false,
        }
        view.request_frame();
        true
    }

    /// Rows pressed and moved: they are carried, over a folder to drop in.
    pub(super) fn drag_rows(&mut self, view: View, pressed: usize, m: &desktop::window::Mouse, l: &Layout) -> bool {
        let tree = &mut self.explorer;
        let Some(drag) = &tree.manage.drag else { return true };
        if !drag.going {
            let far = (m.x - drag.from.0).hypot(m.y - drag.from.1) >= 5. * self.glyphs.scale;
            let Some(row) = tree.rows.get(pressed) else { return true };
            // A repository stays where it is.
            if !far || tree.head(row).is_some() || tree.roots.get(row.root).is_none_or(|root| root.key.is_none()) {
                return true;
            }
            let paths = if tree.selected.contains(&row.path) { tree.chosen() } else { vec![row.path.clone()] };
            let Some(drag) = &mut tree.manage.drag else { return true };
            drag.going = !paths.iter().any(String::is_empty);
            drag.paths = paths;
            tree.hover = None;
        }
        // Near an end the list goes on by itself.
        let edge = f64::from(l.step);
        if m.y < f64::from(l.list.y) + edge / 2. {
            tree.offset = (tree.offset - 1.).max(0.);
        } else if m.y > f64::from(l.list.y + l.list.height) - edge / 2. {
            tree.offset = (tree.offset + 1.).min(tree.rows.len().saturating_sub(l.count()) as f64);
        }
        let over = l.actions(tree).find_map(|(a, r)| match a {
            Action::Row(i) if r.contains(m.x, m.y) => tree.rows.get(i),
            _ => None,
        });
        let target = match over {
            Some(row) if row.folder => row.path.clone(),
            Some(row) => parent_of(&row.path).to_owned(),
            None => String::new(),
        };
        // Between a repository and the folder around it, and never from one
        // repository into another: each has its own past.
        let of = |path: &str| tree.within(path).map(|(at, _)| at);
        let near = |from: usize, to: usize| from == to || tree.around(from, to).or_else(|| tree.around(to, from)).is_some();
        let goes = |to: usize| tree.manage.drag.as_ref().is_some_and(|drag| drag.paths.iter().all(|path| of(path).is_some_and(|from| near(from, to))));
        let goes = of(&target).is_some_and(goes);
        let Some(drag) = &mut tree.manage.drag else { return true };
        // Never into itself, nor where it already is.
        let fits = goes
            && drag.paths.iter().all(|p| target != *p && !target.starts_with(&format!("{p}/")))
            && !drag.paths.iter().all(|p| parent_of(p) == target);
        let target = fits.then_some(target);
        if drag.target != target {
            drag.target = target;
            drag.since = Instant::now();
        }
        native::set_pointer(if drag.target.is_some() { Pointer::Link } else { Pointer::Arrow });
        view.request_frame();
        true
    }

    pub(super) fn drop_rows(&mut self, view: View, _l: &Layout) {
        let tree = &mut self.explorer;
        tree.pressed = None;
        let Some(drag) = tree.manage.drag.take() else { return };
        let Some(target) = drag.target.filter(|_| drag.going) else {
            view.request_frame();
            return;
        };
        let acts = drag
            .paths
            .iter()
            .map(|from| {
                let name = from.rsplit('/').next().unwrap_or(from);
                let to = if target.is_empty() { name.to_owned() } else { format!("{target}/{name}") };
                Act::Move { from: from.clone(), to }
            })
            .collect();
        self.run_acts(view, Op::Move, acts);
    }
}

impl Explorer {
    /// The list came after something was done: what it made is chosen.
    pub(super) fn choose_made(&mut self) {
        let tree = self;
        let waits = |path: &String| tree.within(path).is_some_and(|(at, _)| tree.roots[at].pending.is_some());
        if tree.manage.choose.is_empty() || tree.manage.choose.iter().any(waits) {
            return;
        }
        let made = std::mem::take(&mut tree.manage.choose);
        let shown: Vec<String> = made.into_iter().filter(|p| tree.rows.iter().any(|r| &r.path == p)).collect();
        if let Some(first) = shown.first() {
            tree.selected = shown.iter().cloned().collect();
            tree.cursor = Some(first.clone());
            tree.anchor = Some(first.clone());
        }
    }

    /// Where a new file goes with nothing chosen: at the top, or, where that
    /// has only repositories, in the first one open.
    pub(super) fn top(&self) -> String {
        if self.roots.iter().any(|root| root.id.is_empty()) {
            return String::new();
        }
        let there = || self.roots.iter().filter(|root| !root.missing);
        there().find(|root| self.opened(root)).or_else(|| there().next()).map(|root| root.id.clone()).unwrap_or_default()
    }

    /// The way from one of its folders to a repository that lies in that, and
    /// whose files can be made there.
    fn around(&self, folder: usize, repository: usize) -> Option<String> {
        let (folder, repository) = (&self.roots[folder], &self.roots[repository]);
        let there = folder.id.is_empty() && !repository.id.is_empty() && repository.makes() == Some(true);
        let way = std::path::Path::new(&repository.source.at.folder).strip_prefix(&folder.source.at.folder).ok().filter(|_| there)?;
        way.to_str().filter(|way| !way.is_empty()).map(str::to_owned)
    }

    /// The same move by the paths in the folder around both, for a file that
    /// goes into a repository or back out of it.
    fn across(&self, (from_at, from): (usize, String), (to_at, to): (usize, String)) -> Option<(usize, Act, Option<String>)> {
        if from_at == to_at {
            return Some((from_at, Act::Move { from, to }, None));
        }
        if let Some(way) = self.around(from_at, to_at) {
            return Some((from_at, Act::Move { from, to: format!("{way}/{to}") }, Some(self.roots[to_at].id.clone())));
        }
        let way = self.around(to_at, from_at)?;
        Some((to_at, Act::Move { from: format!("{way}/{from}"), to }, Some(self.roots[from_at].id.clone())))
    }

    /// What asks the computer to do something to a file of the tree, which goes
    /// by its path in the folder it is in.
    pub(super) fn sent(&self, act: &Act) -> Option<(Call, Sent)> {
        let inner = |path: &str| self.within(path).map(|(at, inner)| (at, inner.to_owned()));
        let mut with = None;
        let (at, act) = match act {
            Act::Make { path, folder } => inner(path).map(|(at, path)| (at, Act::Make { path, folder: *folder })),
            Act::Duplicate { path } => inner(path).map(|(at, path)| (at, Act::Duplicate { path })),
            Act::Trash { path } => inner(path).map(|(at, path)| (at, Act::Trash { path })),
            Act::Restore { from, to } => inner(to).map(|(at, to)| (at, Act::Restore { from: from.clone(), to })),
            Act::Move { from, to } => self.across(inner(from)?, inner(to)?).map(|(at, act, other)| {
                with = other;
                (at, act)
            }),
            _ => None,
        }?;
        let root = &self.roots[at];
        Some((root.source.at.call().act(root.key?, act.clone()), Sent { id: root.id.clone(), top: root.top().to_owned(), act, with }))
    }
}
