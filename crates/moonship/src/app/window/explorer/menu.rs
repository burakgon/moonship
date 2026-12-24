//! Context actions stay bound to the computer and catalog the user clicked.
//! A remote path is never interpreted as a local path.
use super::*;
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
    /// A temp project in the folder, as it is.
    NewTemp,
}
const ALL: [Do; 19] = [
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
    Do::NewTemp,
];

pub(super) struct Target {
    source: Source,
    catalog: Arc<Catalog>,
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
        Some(Target { source: source.clone(), catalog: tree.catalog.clone()?, paths, directory, at: None })
    }

    /// Shows the tree's menu as every menu is drawn, what it is of over it:
    /// the file's name, how many are chosen, or the folder's.
    fn tree_menu_at(&mut self, view: View, items: Vec<MenuItem>, target: Target, under: Option<Rect>) {
        let caption = match target.paths.as_slice() {
            // Under the head's "…" the folder is named just above it.
            [] if under.is_some() => String::new(),
            [] => target.catalog.root.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_owned(),
            [one] => one.rsplit('/').next().unwrap_or(one).to_owned(),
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
        let whole = tree.catalog.as_ref().is_some_and(|c| c.whole);
        let paths = match row {
            Some(row) if tree.selected.contains(&row.path) => tree.chosen(),
            Some(row) => vec![row.path.clone()],
            None => vec![],
        };
        let directory = row.is_some_and(|r| r.folder);
        let local = !self.connection.remote();
        let mut items = vec![];
        // A folder's menu, and the tree's own, open a temp project there
        // first, on a computer that has them.
        if paths.len() <= 1 && (directory || row.is_none()) && bar.projects.ready && bar.projects.temps {
            items.push(item("New Temp Project Here", Do::NewTemp));
            items.push(MenuItem::Separator);
        }
        if paths.len() > 1 {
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
                if tree.badges.contains_key(&row.path) {
                    items.push(item("Review Changes", Do::Review));
                }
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
            if local {
                items.push(item(REVEAL, Do::Reveal));
            }
            if let Some((_, name, more)) = self.editor_beside(directory, local) {
                items.push(item(format!("Open in {name}"), Do::OpenIn));
                if more {
                    items.push(item("Open In…", Do::OpenInMenu));
                }
            }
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

    fn folder_items(&self) -> Vec<MenuItem> {
        let tree = &self.explorer;
        let whole = tree.catalog.as_ref().is_some_and(|c| c.whole);
        let mut items = vec![item("Collapse All Folders", Do::Collapse)];
        if whole {
            let hidden = "Show Hidden Files".to_owned();
            items.push(if tree.hidden { MenuItem::Chosen(hidden, MENU + Do::Hidden as isize) } else { item(hidden, Do::Hidden) });
        }
        items.push(item("Refresh", Do::Refresh));
        if tree.source.as_ref().is_some_and(|s| tree.manage_undo_here(s)) {
            items.push(MenuItem::Separator);
            items.push(item("Undo", Do::Undo));
        }
        if !self.connection.remote() {
            items.push(MenuItem::Separator);
            items.push(item(REVEAL, Do::Reveal));
        }
        items
    }

    /// The menu of the "…" at the top: a new file or folder where the
    /// choice is, then the tree's own choices.
    pub(super) fn tree_menu(&mut self, view: View, under: Rect) {
        let mut items = vec![];
        if self.explorer.catalog.as_ref().is_some_and(|c| c.whole) {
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
        if !target.source.current(&self.connection, bar)
            || self.chrome_blocked()
            || !self
                .explorer
                .catalog
                .as_ref()
                .is_some_and(|c| c.project == target.catalog.project)
        {
            return true;
        }
        let id = target.source.at.terminal;
        let first = target.paths.first().cloned();
        let full = Path::new(&target.catalog.root).join(first.as_deref().unwrap_or(""));
        match what {
            Do::RelativePath | Do::Path => {
                self.explorer.selected = target.paths.iter().cloned().collect();
                self.copy_chosen(view, what == Do::RelativePath);
            }
            Do::NewTemp if target.directory || target.paths.is_empty() => {
                let Some(folder) = full.to_str() else { return true };
                self.open_temp(view, folder.trim_end_matches('/').to_owned());
            }
            Do::Find if target.directory => self.find_in_tree(view, first.map(|p| format!("{p}/"))),
            Do::Open | Do::Side if !target.directory => {
                let Some(path) = first else { return true };
                self.open_file(view, id, path, 1);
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
                let opened = crate::app::editors::Target { path: path.to_owned(), line: None, folder: target.directory, root: Some(target.catalog.root.clone()) };
                if what == Do::OpenInMenu {
                    self.editors_menu(view, opened, None);
                } else if let Some((id, ..)) = self.editor_beside(target.directory, !self.connection.remote()) {
                    self.open_in(view, id, opened);
                }
            }
            Do::Review if !target.directory => {
                let Some(path) = first else { return true };
                let of = self.repository_at(&target.catalog.root);
                self.open_change(view, &of, Some(crate::app::changes::Shown::File(path)), "");
            }
            Do::NewFile | Do::NewFolder => {
                let place = first.or(target.at).map(|p| if self.explorer.rows.iter().any(|r| r.path == p && r.folder) { p } else { parent_of(&p).to_owned() });
                self.start_name(view, Some(place.unwrap_or_default()), what == Do::NewFolder, None);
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
            Do::Refresh if self.explorer.pending.is_none() => self.explorer.load(view.waker(), false),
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
    /// Whether something done in this folder can be undone.
    fn manage_undo_here(&self, source: &Source) -> bool {
        self.manage.can_undo(source)
    }
}
