//! Context actions stay bound to the computer and the files the user clicked.
//! A remote path is never interpreted as a local path.
use super::*;
use crate::app::projects::way;
const MENU: isize = 1 << 19;

/// What an item of the tree's menus does, by its number after `MENU`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Do {
    Open,
    Side,
    Find,
    RelativePath,
    Path,
    Reveal,
    Review,
    NewFile,
    NewFolder,
    Rename,
    Duplicate,
    Trash,
    Collapse,
    Hidden,
    Refresh,
    Undo,
    /// actions: Open In, with the editor used last and with another.
    OpenIn,
    OpenInMenu,
    /// A shell in the folder, as it is.
    Shell,
    /// Named in the message of the chat beside it (0.53).
    AddToChat,
}
const ALL: [Do; 20] = [
    Do::Open,
    Do::Side,
    Do::Find,
    Do::RelativePath,
    Do::Path,
    Do::Reveal,
    Do::Review,
    Do::NewFile,
    Do::NewFolder,
    Do::Rename,
    Do::Duplicate,
    Do::Trash,
    Do::Collapse,
    Do::Hidden,
    Do::Refresh,
    Do::Undo,
    Do::OpenIn,
    Do::OpenInMenu,
    Do::Shell,
    Do::AddToChat,
];

pub(super) struct Target {
    source: Source,
    /// The folders of the tree they are in, by the id of each and the key of
    /// its files as far as those were read, and the top of the paths of the
    /// first: none where nothing but repositories is there.
    of: Vec<(String, Option<files::Key>)>,
    top: Option<String>,
    /// The items it is about, top first; none for the folder's own menu.
    paths: Vec<String>,
    directory: bool,
    /// Of the folder's own menu: the row the keys are on, where New File…
    /// and New Folder… make what they make.
    at: Option<String>,
}

fn item(title: impl Into<String>, what: Do) -> MenuItem {
    MenuItem::Choice(title.into(), MENU + what as isize)
}

fn keyed(title: &'static str, what: Do, key: &'static str, held: usize) -> MenuItem {
    MenuItem::Command(title, MENU + what as isize, key, held)
}

const REVEAL: &str = if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" };

impl Viewer {
    fn tree_target(&self, paths: Vec<String>, directory: bool) -> Option<Target> {
        let tree = &self.explorer;
        let bar = self.bar.as_ref()?;
        let source = tree.source.as_ref().filter(|s| s.current(&self.connection, bar))?;
        if tree.alone().is_some_and(|root| root.catalog.is_none()) {
            return None;
        }
        let mut of: Vec<usize> = match paths.as_slice() {
            [] => tree.roots.iter().position(|root| root.id.is_empty()).into_iter().collect(),
            paths => paths.iter().filter_map(|path| Some(tree.within(path)?.0)).collect(),
        };
        of.dedup();
        let top = of.first().map(|&at| tree.roots[at].top().to_owned());
        let of = of.into_iter().map(|at| &tree.roots[at]).map(|root| (root.id.clone(), root.catalog.as_ref().map(|c| c.project))).collect();
        Some(Target { source: source.clone(), of, top, paths, directory, at: None })
    }

    /// Shows the tree's menu as every menu is drawn, what it is of over it:
    /// the file's name, how many are chosen, or the folder's.
    fn tree_menu_at(&mut self, view: View, items: Vec<MenuItem>, target: Target, under: Option<Rect>) {
        let caption = match target.paths.as_slice() {
            // Under the head's "…" the folder is named just above it.
            [] if under.is_some() => String::new(),
            [] => target.top.as_deref().map(|top| last(top.trim_end_matches('/'))).unwrap_or_default().to_owned(),
            [one] => last(&self.explorer.told_path(one)).to_owned(),
            many => format!("{} items", many.len()),
        };
        self.explorer.menu = Some(target);
        self.explorer.pressed = None;
        let mut lines = super::super::floating::lines(&items, &[]);
        if !caption.is_empty() {
            lines.insert(0, crate::app::popup::Line::Caption(caption));
        }
        self.show_menu(view, lines, under);
        if self.control {
            self.context = Some(items);
        }
    }

    /// The menu of a row, of the rows chosen with it, or of the folder's
    /// own empty space.
    pub(super) fn file_menu(&mut self, view: View, i: Option<usize>) {
        let tree = &self.explorer;
        let Some(bar) = &self.bar else { return };
        let row = i.and_then(|i| tree.rows.get(i)).filter(|r| !r.path.is_empty());
        if let Some(root) = row.and_then(|row| tree.head(row)) {
            let (path, missing) = (root.id.clone(), root.missing);
            return self.repository_menu(view, path, missing);
        }
        let whole = row.map_or_else(|| tree.whole(), |row| tree.roots.get(row.root).is_some_and(|root| root.key.is_some()));
        let paths = match row {
            Some(row) if tree.selected.contains(&row.path) => tree.chosen(),
            Some(row) => vec![row.path.clone()],
            None => vec![],
        };
        let directory = row.is_some_and(|r| r.folder);
        let mut items = vec![];
        // A folder's menu, and the tree's own, open a shell there first, on
        // a computer where one can be without a project.
        let folder = directory || row.is_none() && tree.roots.iter().any(|root| root.id.is_empty());
        if paths.len() <= 1 && folder && bar.projects.ready && bar.projects.temps {
            items.push(item("New Terminal Here", Do::Shell));
            items.push(MenuItem::Separator);
        }
        // What the chat beside them can be told of, where there is one.
        let tells = tree.source.as_ref().is_some_and(|source| self.chat_beside(source.at.terminal).is_some());
        if paths.len() > 1 {
            if tells {
                items.push(item("Add to Chat", Do::AddToChat));
                items.push(MenuItem::Separator);
            }
            items.push(item(format!("Duplicate {} Items", paths.len()), Do::Duplicate));
            items.push(item("Copy Relative Paths", Do::RelativePath));
            items.push(item("Copy Paths", Do::Path));
            items.push(MenuItem::Separator);
            items.push(item(format!("Move {} Items to Trash", paths.len()), Do::Trash));
        } else if let Some(row) = row {
            if directory {
                items.push(item("Find in Folder", Do::Find));
            } else {
                items.push(item("Open", Do::Open));
                if bar.can_dock_file() {
                    items.push(item("Open to the Side", Do::Side));
                }
                if tree.badge(row).is_some() {
                    items.push(item("Review Changes", Do::Review));
                }
            }
            if tells {
                items.push(item("Add to Chat", Do::AddToChat));
            }
            if whole {
                items.push(MenuItem::Separator);
                items.push(item("New File…", Do::NewFile));
                items.push(item("New Folder…", Do::NewFolder));
                items.push(MenuItem::Separator);
                items.push(keyed("Rename…", Do::Rename, "\r", 0));
                // ⌘D is Split Right's on a Mac: Duplicate has a key on Linux alone.
                items.push(if cfg!(target_os = "linux") { keyed("Duplicate", Do::Duplicate, "d", modifiers::COMMAND) } else { item("Duplicate", Do::Duplicate) });
            } else {
                items.push(MenuItem::Separator);
            }
            items.push(keyed("Copy Relative Path", Do::RelativePath, "c", modifiers::COMMAND | modifiers::OPTION | modifiers::SHIFT));
            items.push(keyed("Copy Path", Do::Path, "c", modifiers::COMMAND | modifiers::OPTION));
            items.push(MenuItem::Separator);
            items.extend(self.outside_items(directory));
            // What puts it away stands last.
            if whole {
                items.push(MenuItem::Separator);
                items.push(keyed("Move to Trash", Do::Trash, "\u{8}", modifiers::COMMAND));
            }
        } else {
            if whole {
                items.push(item("New File…", Do::NewFile));
                items.push(item("New Folder…", Do::NewFolder));
                items.push(MenuItem::Separator);
            }
            items.extend(self.folder_items());
        }
        let Some(target) = self.tree_target(paths, directory) else { return };
        self.tree_menu_at(view, items, target, None);
    }

    /// The menu of a repository of several, which is a folder at the top of the
    /// tree: what is done in it. Its name and its place are its project's.
    fn repository_menu(&mut self, view: View, path: String, missing: bool) {
        let Some(bar) = &self.bar else { return };
        let mut items = vec![];
        if !missing {
            if bar.projects.ready && bar.projects.temps {
                items.extend([item("New Terminal Here", Do::Shell), MenuItem::Separator]);
            }
            items.extend([item("Find in Folder", Do::Find), MenuItem::Separator]);
            items.extend([item("New File…", Do::NewFile), item("New Folder…", Do::NewFolder), MenuItem::Separator]);
        }
        items.push(keyed("Copy Path", Do::Path, "c", modifiers::COMMAND | modifiers::OPTION));
        if !missing {
            items.push(MenuItem::Separator);
            items.extend(self.outside_items(true));
        }
        if matches!(items.last(), Some(MenuItem::Separator)) {
            items.pop();
        }
        let Some(target) = self.tree_target(vec![path], true) else { return };
        self.tree_menu_at(view, items, target, None);
    }

    /// Where an item is shown or opened beside Moonship.
    fn outside_items(&self, directory: bool) -> Vec<MenuItem> {
        let local = !self.connection.remote();
        let mut items = vec![];
        if local {
            items.push(item(REVEAL, Do::Reveal));
        }
        if let Some((_, name, more)) = self.editor_beside(directory, local) {
            items.push(item(format!("Open in {name}"), Do::OpenIn));
            if more {
                items.push(item("Open In…", Do::OpenInMenu));
            }
        }
        items
    }

    fn folder_items(&self) -> Vec<MenuItem> {
        let tree = &self.explorer;
        let mut items = vec![item("Collapse All Folders", Do::Collapse)];
        if tree.whole() {
            let hidden = "Show Hidden Files".to_owned();
            items.push(if tree.hidden { MenuItem::Chosen(hidden, MENU + Do::Hidden as isize) } else { item(hidden, Do::Hidden) });
        }
        items.push(item("Refresh", Do::Refresh));
        if tree.source.as_ref().is_some_and(|s| tree.manage_undo_here(s)) {
            items.push(MenuItem::Separator);
            items.push(item("Undo", Do::Undo));
        }
        if !self.connection.remote() && tree.roots.iter().any(|root| root.id.is_empty()) {
            items.push(MenuItem::Separator);
            items.push(item(REVEAL, Do::Reveal));
        }
        items
    }

    /// The menu of the "…" at the top: a new file or folder where the
    /// choice is, then the tree's own choices.
    pub(super) fn tree_menu(&mut self, view: View, under: Rect) {
        let mut items = vec![];
        if self.explorer.whole() {
            items.extend([item("New File…", Do::NewFile), item("New Folder…", Do::NewFolder), MenuItem::Separator]);
        }
        items.extend(self.folder_items());
        let Some(mut target) = self.tree_target(vec![], true) else { return };
        target.at = self.explorer.cursor.clone();
        self.tree_menu_at(view, items, target, Some(under));
        // It ends the head, at the panel's edge: the menu ends under it.
        self.menu_to_end(under);
    }

    pub(in crate::app::window) fn file_menu_input(&mut self, view: View, event: &Event) -> bool {
        let Event::Command(n) = event else { return false };
        let Some(what) = n.checked_sub(MENU).and_then(|i| ALL.get(usize::try_from(i).ok()?)).copied() else {
            return false;
        };
        let Some(target) = self.explorer.menu.take() else {
            return true;
        };
        let Some(bar) = self.bar.as_ref() else { return true };
        // The files are those it was opened for.
        let is = |(id, key): &(String, Option<files::Key>)| {
            let root = self.explorer.roots.iter().find(|root| root.id == *id);
            root.is_some_and(|root| key.is_none() || root.catalog.as_ref().map(|c| c.project) == *key)
        };
        if !target.source.current(&self.connection, bar) || self.chrome_blocked() || !target.of.iter().all(is) {
            return true;
        }
        let id = target.source.at.terminal;
        let first = target.paths.first().cloned();
        let inner = first.as_ref().and_then(|path| self.explorer.within(path)).map(|(_, inner)| inner.to_owned());
        let full = target.top.as_deref().map(|top| Path::new(top).join(inner.as_deref().unwrap_or_default())).unwrap_or_default();
        match what {
            Do::RelativePath | Do::Path => {
                self.explorer.selected = target.paths.iter().cloned().collect();
                self.copy_chosen(view, what == Do::RelativePath);
            }
            Do::AddToChat => {
                let tree = &self.explorer;
                let base = target.source.at.folder.clone();
                let files = target.paths.iter().filter_map(|path| {
                    let (at, inner) = tree.within(path)?;
                    let folder = &tree.roots[at].source.at.folder;
                    Some((folder.clone(), inner.to_owned(), if tree.several() { way(&base, folder) } else { String::new() }))
                });
                // Of several repositories where the agent works over all of
                // them, by the way from the folder that has them.
                let by_repository = bar.projects.workspace(id).is_some_and(|ws| ws.by_repository());
                let files = files.map(|(folder, path, way)| if by_repository || way.is_empty() { (folder, path) } else { (folder, if path.is_empty() { way } else { format!("{way}/{path}") }) }).collect();
                self.name_files(view, id, files);
            }
            Do::Shell if target.directory || target.paths.is_empty() => {
                let Some(folder) = full.to_str() else { return true };
                self.open_loose(view, folder.trim_end_matches('/').to_owned());
            }
            Do::Find if target.directory => self.find_in_tree(view, first.as_deref()),
            Do::Open | Do::Side if !target.directory => {
                let Some(path) = first else { return true };
                self.open_in_tree(view, id, &path, 1);
                // The file opened has the keys, as when it is pressed.
                self.explorer.focused = false;
                if what == Do::Side
                    && let Some(file) = &mut self.files
                {
                    file.split.get_or_insert(5000);
                    file.terminal_focus = false;
                }
            }
            Do::OpenIn | Do::OpenInMenu => {
                let Some(path) = full.to_str() else { return true };
                let opened = crate::app::editors::Target { path: path.to_owned(), line: None, folder: target.directory, root: target.top.clone().map(|top| self.opens_with(top)) };
                if what == Do::OpenInMenu {
                    self.editors_menu(view, opened, None);
                } else if let Some((id, ..)) = self.editor_beside(target.directory, !self.connection.remote()) {
                    self.open_in(view, id, opened);
                }
            }
            Do::Review if !target.directory => {
                let Some(path) = inner else { return true };
                let own = target.of.first().map(|(id, _)| id.clone()).filter(|id| !id.is_empty());
                let of = own.unwrap_or_else(|| self.repository_at(target.top.as_deref().unwrap_or_default()));
                self.open_change(view, &of, Some(crate::app::changes::Shown::File(path)), "");
            }
            Do::NewFile | Do::NewFolder => {
                let place = first.or(target.at).map(|p| if self.explorer.rows.iter().any(|r| r.path == p && r.folder) { p } else { parent_of(&p).to_owned() });
                self.start_name(view, Some(place.unwrap_or_else(|| self.explorer.top())), what == Do::NewFolder, None);
            }
            Do::Rename => {
                if let Some(path) = first {
                    self.start_name(view, None, target.directory, Some(path));
                }
            }
            Do::Duplicate | Do::Trash => {
                self.explorer.selected = target.paths.iter().cloned().collect();
                self.explorer.cursor = first;
                if what == Do::Trash {
                    self.trash_chosen(view);
                } else {
                    self.duplicate_chosen(view);
                }
            }
            Do::Collapse => self.explorer.collapse_all(),
            Do::Hidden => {
                let hidden = !self.explorer.hidden;
                self.explorer.show_hidden(view, hidden);
            }
            Do::Refresh => self.explorer.load(view.waker(), false),
            Do::Undo => self.undo_in_tree(view),
            Do::Reveal if !self.connection.remote() && full.is_absolute() && !self.control => {
                let _ = std::thread::Builder::new().name("reveal-file".into()).spawn(move || {
                    #[cfg(target_os = "macos")]
                    let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(full).status();
                    #[cfg(target_os = "linux")]
                    if let Some(dir) = if full.is_dir() { Some(full.as_path()) } else { full.parent() } {
                        let _ = std::process::Command::new("xdg-open").arg(dir).status();
                    }
                });
            }
            _ => {}
        }
        view.request_frame();
        true
    }
}

impl Explorer {
    /// Whether files can be made in it: of several repositories in one of
    /// those that are there.
    fn whole(&self) -> bool {
        self.alone().map_or_else(|| self.roots.iter().any(|root| !root.missing), |root| root.key.is_some())
    }

    /// Whether something done in this folder can be undone.
    fn manage_undo_here(&self, source: &Source) -> bool {
        self.manage.can_undo(source)
    }
}
