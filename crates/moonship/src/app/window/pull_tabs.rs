//! A pull request as a tab of its workspace (0.31): in the workspace's
//! strip after its Terminals and files, named by its number and title, with
//! its own ×; beside the chat with ⌘D, as a file is; kept across a restart.
//! The page in it is `PullPage`'s; the window holds which is in front. Which
//! tabs there are, and where each stands, is one list for all windows, as it
//! is one on the disk: each shows those of its own workspaces.
use super::*;
use std::cell::RefCell;
use crate::app::pull_page::PullPage;
use crate::app::sidebar::documents::Document;

/// The kind of what is kept of the tabs, one file for all.
const KEPT: &str = "pull-tabs";

/// A pull request's tab in a workspace's strip.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PullTab {
    /// Its key among the documents' tabs.
    pub tab: u64,
    /// The computer and the workspace whose strip it stands in, and the
    /// repository of that the pull request is in: the workspace again, where
    /// it has one.
    pub computer: String,
    pub workspace: String,
    pub of: String,
    pub number: u64,
    pub url: String,
    /// Its share of the main area where it stands beside the chat, in
    /// ten-thousandths, as a file's.
    pub split: Option<u16>,
}

thread_local! {
    /// The tabs there are, in every window; and whether those kept before
    /// were read.
    static TABS: RefCell<(Vec<PullTab>, bool)> = const { RefCell::new((Vec::new(), false)) };
}

/// Those there are, as they are now.
pub(super) fn tabs() -> Vec<PullTab> {
    TABS.with_borrow(|(tabs, _)| tabs.clone())
}

/// Changes something about them, and nothing else: no window is called.
fn change<R>(act: impl FnOnce(&mut Vec<PullTab>) -> R) -> R {
    TABS.with_borrow_mut(|(tabs, _)| act(tabs))
}

/// The key of the tab of a workspace, or of one of its repositories.
pub(super) fn tab_of(computer: &str, id: &str) -> Option<u64> {
    TABS.with_borrow(|(tabs, _)| tabs.iter().find(|tab| tab.of == id && tab.computer == computer).map(|tab| tab.tab))
}

impl Viewer {
    /// Whether a document's key is a pull request's tab.
    pub(super) fn is_pull_tab(&self, key: u64) -> bool {
        TABS.with_borrow(|(tabs, _)| tabs.iter().any(|tab| tab.tab == key))
    }

    /// The page of a workspace, where it waits behind its tab or was closed
    /// a while ago, taken out to stand in front.
    fn take_parked_pull(&mut self, id: &str) -> Option<PullPage> {
        let at = self.pull_pages.iter().position(|page| page.id == id && page.connection.same(&self.connection))?;
        Some(self.pull_pages.remove(at))
    }

    /// Makes sure the workspace `id`, or the repository `id` of one, has the
    /// tab of pull request `number`, and that its workspace is the one in
    /// front: the tab joins its strip.
    pub(super) fn open_pull_tab(&mut self, view: View, id: &str, number: u64, url: &str) {
        let computer = self.connection.name().to_owned();
        let workspace = self.bar.as_ref().and_then(|bar| bar.projects.row_of(id)).map_or_else(|| id.to_owned(), |ws| ws.id.clone());
        change(|tabs| match tabs.iter_mut().find(|tab| tab.of == id && tab.computer == computer) {
            Some(tab) => {
                if number != 0 {
                    tab.number = number;
                }
                if !url.is_empty() {
                    url.clone_into(&mut tab.url);
                }
            }
            None => tabs.push(PullTab { tab: crate::app::files::next_tab(), computer: computer.clone(), workspace: workspace.clone(), of: id.to_owned(), number, url: url.to_owned(), split: None }),
        });
        self.keep_pull_tabs();
        self.close_middle(view);
        // Its workspace in front, as a press on its row brings it: at its
        // first Terminal, or on the page of new work with nothing open there.
        let in_front = self.bar.as_ref().and_then(Bar::workspace_in_front).is_some_and(|ws| ws.id == workspace);
        if !in_front {
            if let Some(first) = self.first_terminal(id) {
                self.show_on(view, &computer, first);
            } else if self.bar.as_ref().is_some_and(|bar| bar.projects.find(&workspace).is_some()) {
                self.workspace_page(view, &workspace);
            }
        }
    }

    /// Brings the tab of `key` to the front: its page in the tab's room.
    pub(super) fn show_pull_tab(&mut self, view: View, key: u64) {
        let Some(tab) = tabs().into_iter().find(|tab| tab.tab == key) else { return };
        // It has the keys from now, and no field of the panel.
        self.shipping.let_go();
        self.explorer.focused = false;
        if self.pull_page.as_ref().is_some_and(|page| page.id == tab.of && page.connection.same(&self.connection)) {
            self.pull_focus = true;
            return;
        }
        self.park_editor();
        let page = match self.take_parked_pull(&tab.of) {
            Some(page) => page,
            None => PullPage::open(view, self.connection.clone(), tab.of.clone(), tab.number, tab.url.clone()),
        };
        self.pull_page = Some(page);
        self.pull_focus = true;
        self.tell_page_its_agent();
        view.request_frame();
    }

    /// The page in front goes behind its tab; the tab stays.
    pub(super) fn park_pull(&mut self) {
        if let Some(page) = self.pull_page.take() {
            self.pull_pages.insert(0, page);
            // Every open tab keeps its page; closed ones are kept a while,
            // and one with words not sent until they are.
            let (mut n, most) = (0, PULLS_KEPT + tabs().len());
            self.pull_pages.retain(|page| {
                n += 1;
                n <= most || page.unsent()
            });
        }
    }

    /// Closes the tab of `key`: its page is kept a while, with what was
    /// written in it.
    pub(super) fn close_pull_tab(&mut self, view: View, key: u64) {
        let Some(tab) = change(|tabs| tabs.iter().position(|tab| tab.tab == key).map(|at| tabs.remove(at))) else { return };
        if self.pull_page.as_ref().is_some_and(|page| page.id == tab.of && page.connection.same(&self.connection)) {
            self.park_pull();
            self.document_closed(key);
        }
        self.keep_pull_tabs();
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        view.request_frame();
    }

    /// ⌘D on the tab: beside the chat, or back.
    pub(super) fn split_pull_tab(&mut self, key: u64) {
        self.pull_focus |= change(|tabs| {
            let tab = tabs.iter_mut().find(|tab| tab.tab == key);
            tab.map(|tab| tab.split = if tab.split.is_some() { None } else { Some(5000) }).is_some()
        });
        self.keep_pull_tabs();
    }

    /// The edge between it and the chat was dragged.
    pub(super) fn share_pull_tab(&mut self, key: u64, share: u16) {
        change(|tabs| tabs.iter_mut().filter(|tab| tab.tab == key).for_each(|tab| tab.split = Some(share)));
    }

    /// The tabs of the workspace in front, for its strip.
    pub(super) fn pull_documents(&self, workspace: Option<&str>) -> Vec<Document> {
        let Some(workspace) = workspace else { return Vec::new() };
        tabs()
            .into_iter()
            .filter(|tab| tab.workspace == workspace && tab.computer == self.connection.name() && self.bar.as_ref().is_none_or(|bar| bar.keeps(&tab.of)))
            .map(|tab| {
                let in_front = self.pull_page.as_ref().is_some_and(|page| page.id == tab.of && page.connection.same(&self.connection));
                let page = self.pull_page.iter().chain(&self.pull_pages).find(|page| page.id == tab.of && page.connection.same(&self.connection));
                let row = self.bar.as_ref().and_then(|bar| bar.projects.row_of(&tab.workspace));
                let of = row.filter(|ws| ws.several()).and_then(|ws| ws.repository(&tab.of)).map(|of| &*of.short);
                let called = || if tab.number == 0 { "Pull request".to_owned() } else { crate::app::pull_marks::called(of, tab.number) };
                let name = page.map_or_else(called, |page| page.tab_name(of));
                Document { key: tab.tab, review: false, pull: true, path: name, edited: false, active: in_front, split: tab.split }
            })
            .collect()
    }

    /// The room of the tab in front: the main area under the strip, or
    /// its part beside the chat.
    pub(super) fn pull_room(&self) -> Rect {
        self.bar.as_ref().map_or_else(|| Rect { x: 0, y: 0, width: self.size.0 as i32, height: self.size.1 as i32 }, Bar::file_area)
    }

    /// Keeps the open tabs, of every window, so that they come back after a
    /// restart.
    pub(super) fn keep_pull_tabs(&self) {
        let Some(path) = crate::app::kept::path(KEPT, &["tabs"]) else { return };
        let mut lines = String::new();
        for tab in tabs() {
            let split = tab.split.map_or_else(String::new, |share| share.to_string());
            // The repository only where the workspace has several: a line of
            // one is as every window knows it.
            let of = if tab.of == tab.workspace { String::new() } else { format!("\t{}", tab.of) };
            lines.push_str(&format!("{}\t{}\t{}\t{}\t{}{of}\n", tab.computer, tab.workspace, tab.number, split, tab.url));
        }
        let _ = crate::app::kept::put(&path, lines.as_bytes());
    }

    /// The tabs kept by the program before, as they were, once. Their pages
    /// open once one is shown, and read their pull request anew.
    pub(super) fn bring_back_pull_tabs(&mut self) {
        if TABS.with_borrow_mut(|(_, read)| std::mem::replace(read, true)) {
            return;
        }
        let Some(path) = crate::app::kept::path(KEPT, &["tabs"]) else { return };
        let Ok(Some(bytes)) = crate::app::kept::read(&path) else { return };
        for line in String::from_utf8_lossy(&bytes).lines() {
            let mut parts = line.splitn(6, '\t');
            let (Some(computer), Some(workspace), Some(number), Some(split), url) = (parts.next(), parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
            let of = parts.next().filter(|of| !of.is_empty()).unwrap_or(workspace);
            let Ok(number) = number.parse::<u64>() else { continue };
            if workspace.is_empty() || tab_of(computer, of).is_some() {
                continue;
            }
            let split = split.parse::<u16>().ok().filter(|share| (1..10000).contains(share));
            let tab = PullTab { tab: crate::app::files::next_tab(), computer: computer.to_owned(), workspace: workspace.to_owned(), of: of.to_owned(), number, url: url.unwrap_or_default().to_owned(), split };
            change(|tabs| tabs.push(tab));
        }
    }

    /// Tabs of a workspace that is gone go with it, and its pages. Those of a
    /// repository that was taken out of a project wait until it is back.
    pub(super) fn forget_pull_tabs(&mut self) {
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.projects.ready) else { return };
        let computer = self.connection.name().to_owned();
        self.pull_pages.retain(|page| !page.connection.same(&self.connection) || bar.keeps(&page.id) || bar.projects.taken_out(&page.id));
        let fewer = change(|tabs| {
            let before = tabs.len();
            tabs.retain(|tab| tab.computer != computer || bar.keeps(&tab.workspace));
            tabs.len() < before
        });
        if fewer {
            self.keep_pull_tabs();
        }
    }
}

/// How many closed pages are kept, with what was written on them.
pub(super) const PULLS_KEPT: usize = 8;
