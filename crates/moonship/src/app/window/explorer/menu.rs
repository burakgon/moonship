//! Context actions stay bound to the computer and catalog the user clicked.
//! A remote path is never interpreted as a local path.
use super::*;
const MENU: isize = 1 << 19;
const OPEN: isize = MENU;
const SIDE: isize = MENU + 1;
const ENTER: isize = MENU + 2;
const RELATIVE: isize = MENU + 3;
const FULL: isize = MENU + 4;
const REVEAL: isize = MENU + 5;
const REVIEW: isize = MENU + 6;
/// actions: Open In, with the editor used last and with another.
const OPEN_IN: isize = MENU + 7;
const OPEN_IN_MENU: isize = MENU + 8;

pub(super) struct Target {
    source: Source,
    catalog: Arc<Catalog>,
    path: String,
    directory: bool,
}

impl Viewer {
    pub(super) fn file_menu(&mut self, view: View, i: usize) {
        let tree = &self.explorer;
        let Some(bar) = &self.bar else { return };
        let Some(source) = tree.source.as_ref().filter(|s| s.current(&self.connection, bar)) else {
            return;
        };
        let (Some(catalog), Some(row)) = (&tree.catalog, tree.rows.get(i)) else {
            return;
        };
        let path = row.path(catalog).to_owned();
        let directory = row.directory;
        let mut items = vec![];
        // What the menu is of, over its items.
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        if directory {
            items.push(MenuItem::Choice("Find in Folder".into(), ENTER));
        } else {
            items.push(MenuItem::Choice("Open".into(), OPEN));
            if bar.can_dock_file() {
                items.push(MenuItem::Choice("Open to the Side".into(), SIDE));
            }
            if tree.badges.contains_key(&path) {
                items.push(MenuItem::Choice("Review Changes".into(), REVIEW));
            }
        }
        items.push(MenuItem::Separator);
        items.push(MenuItem::Choice("Copy Relative Path".into(), RELATIVE));
        items.push(MenuItem::Choice("Copy Path".into(), FULL));
        if !source.computer.remote() {
            let label = if cfg!(target_os = "macos") {
                "Show in Finder"
            } else {
                "Show in File Manager"
            };
            items.push(MenuItem::Choice(label.into(), REVEAL));
        }
        if let Some((_, name, more)) = self.editor_for(directory) {
            items.push(MenuItem::Choice(format!("Open in {name}"), OPEN_IN));
            if more {
                items.push(MenuItem::Choice("Open In…".into(), OPEN_IN_MENU));
            }
        }
        self.explorer.menu = Some(Target {
            source: source.clone(),
            catalog: catalog.clone(),
            path,
            directory,
        });
        self.explorer.pressed = None;
        // The one menu, as every other.
        let mut lines = super::super::floating::lines(&items, &[]);
        if !name.is_empty() {
            lines.insert(0, crate::app::popup::Line::Caption(name));
        }
        self.show_menu(view, lines, None);
        if self.control {
            self.context = Some(items);
        }
    }

    pub(in crate::app::window) fn file_menu_input(&mut self, view: View, event: &Event) -> bool {
        let Event::Command(n) = event else { return false };
        if !(MENU..=OPEN_IN_MENU).contains(n) {
            return false;
        }
        let Some(target) = self.explorer.menu.take() else {
            return true;
        };
        let Some(bar) = self.bar.as_ref() else { return true };
        if !target.source.current(&self.connection, bar)
            || self.blocking_dialog()
            || !self
                .explorer
                .catalog
                .as_ref()
                .is_some_and(|c| Arc::ptr_eq(c, &target.catalog))
        {
            return true;
        }
        let id = target.source.terminal;
        let full = Path::new(&target.catalog.root).join(&target.path);
        match *n {
            RELATIVE => self.copy_and_say(view, &target.path),
            FULL => {
                if let Some(s) = full.to_str() {
                    self.copy_and_say(view, s);
                }
            }
            ENTER if target.directory => self.find_in_tree(view, Some(format!("{}/", target.path))),
            OPEN | SIDE if !target.directory => {
                self.open_file(view, id, target.path, 1);
                if *n == SIDE
                    && let Some(file) = &mut self.files
                {
                    file.split.get_or_insert(5000);
                    file.terminal_focus = false;
                }
            }
            OPEN_IN | OPEN_IN_MENU => {
                let Some(path) = full.to_str() else { return true };
                let opened = crate::app::editors::Target { path: path.to_owned(), line: None, folder: target.directory, root: Some(target.catalog.root.clone()) };
                if *n == OPEN_IN_MENU {
                    self.editors_menu(view, opened, None);
                } else if let Some((id, ..)) = self.editor_for(target.directory) {
                    self.open_in(view, id, opened);
                }
            }
            REVIEW if !target.directory => {
                self.open_change(view, crate::app::changes::Shown::File(target.path), "");
            }
            REVEAL if !self.connection.remote() && full.is_absolute() && !self.control => {
                let _ = std::thread::Builder::new().name("reveal-file".into()).spawn(move || {
                    #[cfg(target_os = "macos")]
                    let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(full).status();
                    #[cfg(target_os = "linux")]
                    if let Some(dir) = full.parent() {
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
