//! What the tree is of: the folder the Terminal in front works in, or each
//! repository of a workspace that has several, and what was read of it. The
//! paths of a repository begin with its id in the tree: another can have the
//! same name, and a name can have a "/" in it.
use super::*;
use crate::app::projects::Repository;

/// The longest a listing is waited for.
const LISTING_LONGEST: Duration = Duration::from_secs(60);
/// How long a repository is read before the tree says that it is.
const PATIENCE: Duration = Duration::from_millis(500);

pub(super) struct Reading {
    pub source: Source,
    /// The list, or none where it is as it was.
    reply: mpsc::Receiver<files::Result<Option<Catalog>>>,
    asked: Instant,
    pub status: mpsc::Receiver<status::Changes>,
    /// Listed again by itself: what shows stays unless it changed.
    pub quiet: bool,
}

impl Reading {
    /// What came, or that nothing will: a listing that never comes, as of a
    /// mount that stopped answering, is given up, and the next may go.
    fn heard(&self) -> Option<files::Result<Option<Catalog>>> {
        match self.reply.try_recv() {
            Err(mpsc::TryRecvError::Empty) => (self.asked.elapsed() >= LISTING_LONGEST).then_some(Err(Issue::Slow)),
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Issue::Offline)),
            Ok(result) => Some(result),
        }
    }

    /// Whether it is over, for one whose folder the tree has left.
    pub fn over(&self) -> bool {
        self.heard().is_some()
    }
}

/// A folder the list does not go into, being listed.
struct Listing {
    source: Source,
    path: String,
    reply: mpsc::Receiver<files::Result<Answer>>,
}

/// A folder whose files the tree shows: the one it is of, or a repository of
/// several, which stands at the top of the tree as a folder.
pub(super) struct Root {
    /// The repository's id, or nothing where its files stand at the top of
    /// the tree themselves.
    pub id: String,
    pub name: String,
    pub source: Source,
    /// Its folder is not there any more.
    pub missing: bool,
    /// Whether something in it is not committed, as the panel's other side
    /// knows of all of them.
    pub changed: bool,
    /// Another branch is checked out since its files were listed: they show
    /// until those of that one come.
    pub stale: bool,
    /// Its files are waited for so long that the tree says so.
    pub waited: bool,
    /// The repositories that lie in its folder, by their paths there: each
    /// stands at the top of the tree.
    inner: Vec<String>,
    pub catalog: Option<Arc<Catalog>>,
    /// The key of its project where files can be made, moved and put away
    /// there: its computer told it whole.
    pub key: Option<files::Key>,
    pub pending: Option<Reading>,
    pub badges: status::Changes,
    pub badges_pending: Option<(Source, mpsc::Receiver<status::Changes>)>,
    pub error: Option<Issue>,
    /// What the folders listed when opened hold, by their path.
    pub folders: HashMap<String, Vec<(String, Kind)>>,
    listings: Vec<Listing>,
    /// When it was last listed, what that cost, and the stamp of the list.
    pub listed: Option<Instant>,
    pub cost: Duration,
    pub stamp: Option<files::Key>,
}

/// Where a file of a repository is in the tree, by the id of that and its path
/// there: the repository's own is "".
pub(super) fn path_in(id: &str, inner: &str) -> String {
    match (id, inner) {
        ("", inner) => inner.to_owned(),
        (id, "") => id.to_owned(),
        (id, inner) => format!("{id}/{inner}"),
    }
}

/// The other way round, for a path of the tree that is in the repository.
pub(super) fn inner_in<'a>(id: &str, path: &'a str) -> Option<&'a str> {
    if id.is_empty() {
        return Some(path);
    }
    let rest = path.strip_prefix(id)?;
    if rest.is_empty() { Some(rest) } else { rest.strip_prefix('/') }
}

/// What came in for a root beside its list since it was looked at last.
#[derive(Default)]
pub(super) struct Came {
    /// Its letters are others, or a folder of it holds something else.
    pub letters: bool,
    pub folders: bool,
    /// The folders that could not be read, by their paths there.
    pub unread: Vec<(String, Issue)>,
}

impl Root {
    pub fn new(source: Source) -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            source,
            missing: false,
            changed: false,
            stale: false,
            waited: false,
            inner: vec![],
            catalog: None,
            key: None,
            pending: None,
            badges: status::Changes::new(),
            badges_pending: None,
            error: None,
            folders: HashMap::new(),
            listings: vec![],
            listed: None,
            cost: Duration::ZERO,
            stamp: None,
        }
    }

    /// Where a file of it is in the tree, by its path in the folder.
    pub fn path(&self, inner: &str) -> String {
        path_in(&self.id, inner)
    }

    /// The path in the folder of a path of the tree that is in it.
    pub fn inner<'a>(&self, path: &'a str) -> Option<&'a str> {
        inner_in(&self.id, path)
    }

    /// Whether files can be made, moved and put away there, or nothing while
    /// it is still to be read: a computer of before 0.29 has none of it.
    pub fn makes(&self) -> Option<bool> {
        self.catalog.as_ref().filter(|_| !self.stale).map(|_| self.key.is_some())
    }

    /// Whether another repository of the tree is at this path of its folder.
    pub fn has_inside(&self, path: &str) -> bool {
        self.inner.iter().any(|inner| inner == path)
    }

    /// The folder its paths are in: of one inside a repository the top of
    /// that, once it is read.
    pub fn top(&self) -> &str {
        self.catalog.as_ref().map_or(&self.source.at.folder, |catalog| &catalog.root)
    }

    /// Whether it is still to be read.
    pub fn unread(&self) -> bool {
        self.catalog.is_none() && self.pending.is_none() && self.error.is_none() && !self.missing
    }

    /// Whether its files are waited for long enough to say so.
    pub fn late(&self) -> bool {
        self.catalog.is_none() && self.pending.as_ref().is_some_and(|job| job.asked.elapsed() >= PATIENCE)
    }

    /// Goes on with what was read of the same folder. The first read of it and
    /// the list of the projects can race: only another branch after one that
    /// was told makes its names others.
    fn go_on(&mut self, was: Root) {
        let switched = was.source.branch.is_some() && was.source.branch != self.source.branch;
        let is = std::mem::replace(self, was);
        let several = !is.id.is_empty();
        (self.id, self.name, self.source, self.missing, self.inner) = (is.id, is.name, is.source, is.missing, is.inner);
        if let Some(job) = self.pending.as_mut().filter(|job| !switched && job.source.branch.is_none()) {
            job.source.branch.clone_from(&self.source.branch);
        }
        if switched && several {
            self.stale = self.catalog.is_some();
            (self.stamp, self.key, self.error, self.badges_pending) = (None, None, None, None);
        } else if switched {
            self.forget();
        }
    }

    /// Nothing of it is known any more.
    pub fn forget(&mut self) {
        (self.catalog, self.key, self.error, self.stale) = (None, None, None, false);
        self.badges.clear();
        self.badges_pending = None;
        self.folders.clear();
        self.listings.clear();
    }

    /// It is to be listed otherwise than before: what is folded once it opens
    /// again.
    pub fn list_anew(&mut self, opened: bool) {
        self.folders.clear();
        self.listings.clear();
        self.pending = None;
        if !opened {
            self.catalog = None;
        }
    }

    /// Lists it whole; given the stamp of the list it has, a computer says
    /// only whether that is still it.
    pub fn load(&mut self, waker: Waker, hidden: bool, quiet: bool, known: Option<files::Key>) {
        let source = self.source.clone();
        let computer = source.computer.clone();
        let list = source.at.call();
        let (tx, rx) = mpsc::channel();
        if !quiet {
            self.error = None;
            self.badges_pending = None;
        }
        let (tx_badges, rx_badges) = mpsc::channel();
        let at = source.clone();
        self.listed = Some(Instant::now());
        self.pending = Some(Reading { status: rx_badges, source, reply: rx, quiet, asked: Instant::now() });
        if !self.id.is_empty() && !quiet {
            waker.wake_after(PATIENCE);
        }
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

    /// Asks what a folder the list does not go into holds, by its path there.
    pub fn list_folder(&mut self, waker: Waker, hidden: bool, path: &str) {
        let Some(catalog) = &self.catalog else { return };
        if !catalog.whole || self.listings.iter().any(|l| l.path == path) {
            return;
        }
        let computer = self.source.computer.clone();
        let call = self.source.at.call().act(catalog.project, Act::Folder { path: path.to_owned(), hidden });
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("explorer-folder".into()).spawn(move || {
            let result = computer.stream(false).map_err(|_| Issue::Offline).and_then(|s| files::run(s, computer.remote(), call));
            if tx.send(result).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.listings.push(Listing { source: self.source.clone(), path: path.to_owned(), reply: rx });
        }
    }

    /// Asks again how its files differ from the last commit.
    pub fn read_letters(&mut self, waker: Waker) {
        let Some(catalog) = self.catalog.as_ref().filter(|c| c.git) else { return };
        let root = catalog.root.clone();
        let at = self.source.clone();
        let (tx, rx) = mpsc::channel();
        self.badges_pending = Some((at.clone(), rx));
        let _ = std::thread::Builder::new().name("file-status".into()).spawn(move || {
            if let Some(status) = status::read(&at, &root)
                && tx.send(status).is_ok()
            {
                waker.wake();
            }
        });
    }

    /// Its list, if one came. What was asked of the folder as it no longer is
    /// counts for nothing.
    pub fn heard_list(&mut self) -> Option<(Reading, files::Result<Catalog>)> {
        let result = self.pending.as_ref()?.heard()?;
        let job = self.pending.take()?;
        self.cost = job.asked.elapsed();
        if !job.source.is_now(&self.source) {
            return None;
        }
        match result {
            // As it was: nothing to do.
            Ok(None) => None,
            Ok(Some(catalog)) => Some((job, Ok(catalog))),
            Err(issue) => Some((job, Err(issue))),
        }
    }

    /// Takes the rest of what came in.
    pub fn heard(&mut self) -> Came {
        let mut came = Came::default();
        if let Some((source, rx)) = &self.badges_pending {
            match rx.try_recv() {
                Ok(status) if source.same_folder(&self.source.computer, &self.source.at.folder) && source.branch == self.source.branch => {
                    came.letters = status.len() != self.badges.len() || status.iter().any(|(k, v)| self.badges.get(k).map(|b| b.label()) != Some(v.label()));
                    self.badges = status;
                    self.badges_pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                _ => self.badges_pending = None,
            }
        }
        let there = self.catalog.is_some();
        for listing in std::mem::take(&mut self.listings) {
            let result = match listing.reply.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    self.listings.push(listing);
                    continue;
                }
                Ok(result) => result,
                Err(_) => Err(Issue::Offline),
            };
            if !there || !listing.source.same_folder(&self.source.computer, &self.source.at.folder) {
                continue;
            }
            match result {
                Ok(Answer::Entries(list)) if self.folders.get(&listing.path) != Some(&list) => {
                    self.folders.insert(listing.path, list);
                    came.folders = true;
                }
                Ok(_) => {}
                Err(issue) => came.unread.push((listing.path, issue)),
            }
        }
        came
    }
}

impl Explorer {
    /// Whether it is of several repositories, each a folder at its top.
    pub(super) fn several(&self) -> bool {
        self.roots.iter().any(|root| !root.id.is_empty())
    }

    /// The one folder it is of.
    pub(super) fn alone(&self) -> Option<&Root> {
        self.roots.first().filter(|_| !self.several())
    }

    /// Which of its folders a path of the tree is in, and the path there: of
    /// a repository's own folder "".
    pub(super) fn within<'a>(&self, path: &'a str) -> Option<(usize, &'a str)> {
        // What stands beside the repositories comes after them.
        self.roots.iter().enumerate().find_map(|(at, root)| Some((at, root.inner(path)?)))
    }

    /// Whether a path of the tree is a repository itself: not one to rename,
    /// to move or to put away.
    pub(super) fn heads(&self, path: &str) -> bool {
        self.roots.iter().any(|root| !root.id.is_empty() && root.id == path)
    }

    /// Whether the files of one of its folders show.
    pub(super) fn opened(&self, root: &Root) -> bool {
        root.id.is_empty() || self.expanded.contains(&root.id)
    }

    /// The same as it is written: a file of a repository after that one's
    /// name.
    pub(super) fn told_path<'a>(&self, path: &'a str) -> Cow<'a, str> {
        match self.within(path).map(|(at, inner)| (self.roots[at].name.as_str(), inner)) {
            None | Some(("", _)) => path.into(),
            Some((name, "")) => name.to_owned().into(),
            Some((name, inner)) => format!("{name}/{inner}").into(),
        }
    }

    /// The one of its folders something is read in there: of several the
    /// innermost that has it.
    pub(super) fn root_for(&self, folder: &str) -> Option<usize> {
        let of = |root: &Root| if self.several() { Path::new(folder).starts_with(&root.source.at.folder) } else { root.source.at.folder == folder };
        self.roots.iter().enumerate().filter(|(_, root)| of(root)).max_by_key(|(_, root)| root.source.at.folder.len()).map(|(at, _)| at)
    }

    /// Has the tree be of what its workspace has by now, `repositories` where
    /// that has several. What was read of a folder that is still one of them
    /// is kept.
    pub(super) fn follow_roots(&mut self, source: &Source, repositories: &[Repository]) {
        let as_told = |root: &Root| root.source.at.terminal == source.at.terminal && (!repositories.is_empty() || root.source.branch == source.branch);
        if self.told == repositories && self.roots.first().is_some_and(as_told) {
            return;
        }
        let lies_in = |folder: &str| {
            let inside = |one: &Repository| Path::new(&one.folder).strip_prefix(folder).ok()?.to_str().filter(|inside| !inside.is_empty()).map(str::to_owned);
            repositories.iter().filter_map(inside).collect()
        };
        let of = |one: &Repository| Root {
            id: one.id.clone(),
            name: one.name.clone(),
            missing: one.missing,
            inner: lies_in(&one.folder),
            ..Root::new(Source { computer: source.computer.clone(), at: Bar::stands_with(source.at.terminal, one), branch: Some(one.branch.clone()) })
        };
        let mut roots: Vec<Root> = repositories.iter().map(of).collect();
        if !repositories.iter().any(|one| one.folder == source.at.folder) {
            roots.push(Root { inner: lies_in(&source.at.folder), ..Root::new(source.clone()) });
        }
        let mut before = std::mem::take(&mut self.roots);
        let called: Vec<(String, String)> = before.iter().map(|root| (root.id.clone(), root.source.at.folder.clone())).collect();
        let mut switched = vec![];
        for root in &mut roots {
            let Some(at) = before.iter().position(|was| was.source.same_folder(&root.source.computer, &root.source.at.folder)) else { continue };
            let was = before.swap_remove(at);
            let known = was.catalog.is_some();
            root.go_on(was);
            if known && (root.stale || root.catalog.is_none()) {
                switched.push(root.id.clone());
            }
        }
        self.left.extend(before.into_iter().filter_map(|root| root.pending));
        self.roots = roots;
        self.told = repositories.to_vec();
        self.rename_roots(&called);
        self.let_go_of(&switched);
        self.rebuild();
    }

    /// A project of one repository has several by now, or the other way
    /// round: what is open and chosen in the tree stays, by the paths it has
    /// now. `called` are the ids its folders went by.
    fn rename_roots(&mut self, called: &[(String, String)]) {
        let now = |folder: &str| self.roots.iter().find(|root| root.source.at.folder == folder);
        if called.iter().all(|(id, folder)| now(folder).is_none_or(|root| root.id == *id)) {
            return;
        }
        let alone = called.len() == 1;
        let path = |path: &String| {
            let (folder, inner) = called.iter().find_map(|(id, folder)| Some((folder, inner_in(id, path)?)))?;
            Some(now(folder)?.path(inner))
        };
        let mut expanded: HashSet<String> = self.expanded.iter().filter_map(path).collect();
        // The files that were in sight stay so.
        if alone && let Some(root) = called.first().and_then(|(_, folder)| now(folder)).filter(|root| !root.id.is_empty()) {
            expanded.insert(root.id.clone());
        }
        let selected = self.selected.iter().filter_map(path).collect();
        let (cursor, anchor) = (self.cursor.as_ref().and_then(path), self.anchor.as_ref().and_then(path));
        (self.expanded, self.selected, self.cursor, self.anchor) = (expanded, selected, cursor, anchor);
        self.manage = manage::Manage::default();
        self.menu = None;
    }

    /// The names in these repositories are others now, by their ids: what is
    /// done with their files is let go of, and a search begins anew.
    fn let_go_of(&mut self, switched: &[String]) {
        if switched.is_empty() {
            return;
        }
        if !self.several() {
            self.manage = manage::Manage::default();
            (self.filter, self.menu) = (None, None);
            return;
        }
        self.manage.let_go(|path| switched.iter().any(|id| inner_in(id, path).is_some()));
        self.filter = self.filter.take().map(filter::Filter::anew);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::projects::told;
    use crate::review::files::Lazy;

    /// The tree of a workspace as the list tells it, and what was read of the
    /// folders of it that show.
    fn tree(ws: &crate::app::projects::Workspace) -> Explorer {
        let mut tree = Explorer::default();
        put(&mut tree, ws);
        tree
    }

    fn put(tree: &mut Explorer, ws: &crate::app::projects::Workspace) {
        let parted = ws.by_repository();
        let at = sidebar::Stand { terminal: 1, workspace: parted.then(|| ws.id.clone()), folder: ws.folder.clone() };
        let source = Source { computer: tree.source.as_ref().map(|s| s.computer.clone()).unwrap_or_default(), at, branch: (!parted).then(|| ws.branch.clone()) };
        tree.source = Some(source.clone());
        tree.follow_roots(&source, &ws.repositories);
    }

    fn read(tree: &mut Explorer, name: &str, paths: &[&str], folders: &[&str]) {
        let at = tree.roots.iter().position(|root| root.name == name).unwrap_or_else(|| panic!("no {name}"));
        let root = &mut tree.roots[at];
        let key = [u8::try_from(at).unwrap() + 1; 32];
        let lazy = folders.iter().map(|path| Lazy { path: (*path).to_owned(), folder: true, ignored: false }).collect();
        root.catalog = Some(Arc::new(Catalog { root: root.source.at.folder.clone(), project: key, paths: paths.iter().map(|path| (*path).to_owned()).collect(), lazy, whole: true, ..Catalog::default() }));
        root.key = Some(key);
        tree.rebuild();
    }

    fn open(tree: &mut Explorer, told: &[&str]) {
        for path in told {
            let path = tree.rows.iter().find(|row| tree.told_path(&row.path) == *path).unwrap_or_else(|| panic!("no {path} in {:?}", shown(tree))).path.clone();
            tree.expanded.insert(path);
            tree.rebuild();
        }
    }

    /// The rows, each under its folder, as they are told.
    fn shown(tree: &Explorer) -> Vec<String> {
        tree.rows.iter().map(|row| format!("{}{}{}", "  ".repeat(row.depth), tree.label(row), if row.folder { "/" } else { "" })).collect()
    }

    fn in_tree(tree: &Explorer, told: &str) -> String {
        tree.rows.iter().map(|row| &row.path).find(|path| tree.told_path(path) == told).unwrap_or_else(|| panic!("no {told}")).clone()
    }

    #[test]
    fn each_repository_is_a_folder_at_the_top_which_opens_by_itself() {
        let ws = &told::rows("beside")[0];
        let mut tree = tree(ws);
        assert_eq!(shown(&tree), ["web/", "server/"]);
        assert!(tree.several() && tree.alone().is_none());
        read(&mut tree, "web", &["README.md", "src/app.ts"], &[]);
        read(&mut tree, "server", &["README.md", "src/main.rs"], &[]);
        assert_eq!(shown(&tree), ["web/", "server/"]);
        open(&mut tree, &["server", "server/src"]);
        assert_eq!(shown(&tree), ["web/", "server/", "  src/", "    main.rs", "  README.md"]);
        // Two of one name are two files.
        open(&mut tree, &["web"]);
        assert_ne!(in_tree(&tree, "web/README.md"), in_tree(&tree, "server/README.md"));
        // A file read in a folder of one of them, however far down, is there.
        assert_eq!(tree.path_of(&format!("{}/src", ws.repositories[1].folder), "src/main.rs"), Some(in_tree(&tree, "server/src/main.rs")));
        assert_eq!(tree.path_of("/elsewhere", "README.md"), None);
        // First everything in them closes, then they do.
        tree.collapse_all();
        assert_eq!(shown(&tree), ["web/", "  src/", "  README.md", "server/", "  src/", "  README.md"]);
        tree.collapse_all();
        assert_eq!(shown(&tree), ["web/", "server/"]);
    }

    /// Beside repositories in a folder without Git stand its own files, under
    /// them; none of the repositories is there twice.
    #[test]
    fn what_lies_beside_the_repositories_comes_after_them() {
        let mut tree = tree(&told::rows("inside a folder")[0]);
        assert_eq!(shown(&tree), ["api/", "web/"]);
        read(&mut tree, "", &["notes.md"], &["api", "drafts", "web"]);
        assert_eq!(shown(&tree), ["api/", "web/", "drafts/", "notes.md"]);
        assert_eq!((tree.top().as_str(), tree.id_of(2).is_some()), ("", true));
    }

    /// A repository inside another stands at the top as each does, and not in
    /// the folder it is in once more; one that is gone says so.
    #[test]
    fn a_repository_inside_another_is_not_in_its_folder_too() {
        let mut tree = tree(&told::rows("inside a repository")[0]);
        assert_eq!(shown(&tree), ["app/", "engine/", "site/"]);
        let inside = Path::new(&tree.roots[1].source.at.folder).strip_prefix(&tree.roots[0].source.at.folder).unwrap().to_str().unwrap().to_owned();
        read(&mut tree, "app", &["README.md", "packages/ui/a.ts"], &[&inside]);
        open(&mut tree, &["app"]);
        assert!(!shown(&tree).iter().skip(1).any(|row| row == "  engine/" || row == "    engine/"), "{:?}", shown(&tree));
        assert_eq!(tree.rows.iter().filter(|row| tree.head(row).is_some_and(|root| root.missing)).count(), 1);
        assert_eq!(tree.root_for(&tree.roots[1].source.at.folder.clone()), Some(1));
    }

    /// The first repository a project gets beside its own does not close what
    /// was open, nor does taking it out again.
    #[test]
    fn a_project_that_gets_another_repository_keeps_what_was_open() {
        let mut two = told::rows("beside").swap_remove(0);
        let mut one = two.clone();
        one.repositories.clear();
        two.repositories[0].branch.clone_from(&one.branch);
        let mut tree = tree(&one);
        read(&mut tree, "", &["README.md", "src/app.ts", "src/ui/a.ts"], &[]);
        open(&mut tree, &["src"]);
        tree.select_only("src/app.ts");
        let was = shown(&tree);
        assert_eq!(was, ["src/", "  ui/", "  app.ts", "README.md"]);
        put(&mut tree, &two);
        assert_eq!(shown(&tree), ["web/", "  src/", "    ui/", "    app.ts", "  README.md", "server/"]);
        assert_eq!(tree.cursor.as_deref().map(|path| tree.told_path(path).into_owned()).as_deref(), Some("web/src/app.ts"));
        put(&mut tree, &one);
        assert_eq!((shown(&tree), tree.cursor.as_deref()), (was, Some("src/app.ts")));
    }

    /// Another branch in one of them is that one's: its files show until the
    /// new ones are read, and nothing goes on with a name written for the old.
    #[test]
    fn another_branch_in_one_repository_leaves_the_others_alone() {
        let mut ws = told::rows("beside").swap_remove(0);
        let mut tree = tree(&ws);
        read(&mut tree, "web", &["README.md"], &[]);
        read(&mut tree, "server", &["README.md"], &[]);
        open(&mut tree, &["web", "server"]);
        ws.repositories[1].branch = "another".into();
        put(&mut tree, &ws);
        assert_eq!(shown(&tree), ["web/", "  README.md", "server/", "  README.md"]);
        assert_eq!([tree.roots[0].makes(), tree.roots[1].makes()], [Some(true), None]);
        assert!(tree.roots[1].stale && !tree.roots[0].stale);
    }

    /// Files of two repositories chosen together are files: the one between
    /// them is not chosen with them, and what is done goes to each by its id.
    #[test]
    fn a_range_over_two_repositories_leaves_their_names_out() {
        let ws = &told::rows("beside")[0];
        let mut tree = tree(ws);
        read(&mut tree, "web", &["README.md"], &[]);
        read(&mut tree, "server", &["README.md", "src/main.rs"], &[]);
        open(&mut tree, &["web", "server"]);
        let (first, final_one) = (in_tree(&tree, "web/README.md"), in_tree(&tree, "server/README.md"));
        tree.select_only(&first);
        tree.choose(&final_one, false, true);
        let told: Vec<String> = tree.chosen().iter().map(|path| tree.told_path(path).into_owned()).collect();
        assert_eq!(told, ["web/README.md", "server/README.md", "server/src"]);
        let (call, sent) = tree.sent(&Act::Trash { path: final_one.clone() }).unwrap();
        assert_eq!((sent.id, sent.top, sent.with), (ws.repositories[1].id.clone(), ws.repositories[1].folder.clone(), None));
        assert_eq!(call, tree.roots[1].source.at.call().act([2; 32], Act::Trash { path: "README.md".into() }));
        // A file stays in its repository.
        assert!(tree.sent(&Act::Move { from: first, to: format!("{final_one}.old") }).is_none());
        // One chosen alone is that.
        let server = in_tree(&tree, "server");
        tree.select_only(&server);
        assert_eq!(tree.chosen(), [server]);
    }

    /// A file of the folder around the repositories goes into one of them and
    /// back out: that folder is asked, in which both places lie. From one
    /// repository none goes into another.
    #[test]
    fn a_file_goes_into_a_repository_from_the_folder_around_it_and_back() {
        let ws = &told::rows("inside a folder")[0];
        let mut tree = tree(ws);
        read(&mut tree, "", &["notes.md"], &["api", "web"]);
        read(&mut tree, "web", &["src/app.ts"], &[]);
        let web = ws.repositories[1].id.clone();
        let (notes, inside) = ("notes.md".to_owned(), path_in(&web, "src/notes.md"));
        // Before the files of one are read nothing goes there.
        assert!(tree.sent(&Act::Move { from: notes.clone(), to: path_in(&ws.repositories[0].id, "notes.md") }).is_none());
        let around = tree.roots.iter().find(|root| root.id.is_empty()).unwrap();
        let (key, call) = (around.key.unwrap(), around.source.at.call());
        for (from, to, asked) in [(&notes, &inside, ("notes.md", "web/src/notes.md")), (&inside, &notes, ("web/src/notes.md", "notes.md"))] {
            let act = Act::Move { from: asked.0.into(), to: asked.1.into() };
            let sent = manage::Sent { id: String::new(), top: ws.folder.clone(), act: act.clone(), with: Some(web.clone()) };
            assert_eq!(tree.sent(&Act::Move { from: from.clone(), to: to.clone() }), Some((call.clone().act(key, act), sent)));
        }
        read(&mut tree, "api", &["README.md"], &[]);
        assert!(tree.sent(&Act::Move { from: path_in(&ws.repositories[0].id, "README.md"), to: path_in(&web, "README.md") }).is_none());
    }
}
