//! ⌘D and ⇧⌘D with a page in front (0.31): a file, a pull request or a
//! browser page does what its tab's "Move to Right Split" and "Move to
//! Bottom Split" do, never a split of a Terminal that is not in front; and
//! the Panes menu calls them so while such a page is in front.
use super::*;
use crate::app::menus::Command;
use crate::app::sidebar::To;

/// What stands in front in place of a Terminal.
enum PageFront {
    /// A file's or a pull request's tab, by its key; a review's.
    Document(u64, bool),
    Browser(u32),
}

impl Viewer {
    fn page_front(&self) -> Option<PageFront> {
        let bar = self.bar.as_ref()?;
        if let Some(document) = bar.open_documents().iter().find(|document| document.active) {
            // In the whole area, or beside the Terminal with the keys.
            let keys = if document.pull { self.pull_focus } else { self.files.as_ref().is_some_and(|file| file.tab == document.key && !file.terminal_focus) };
            if bar.file_replaces_terminal() || bar.file_dock().is_some() && keys {
                return Some(PageFront::Document(document.key, document.review));
            }
        }
        let key = bar.browsers.selection()?;
        // A page beside a Terminal is in a split already: the Terminal's
        // split goes on as ever.
        (bar.split_of(key).len() <= 1).then_some(PageFront::Browser(key))
    }

    /// ⌘D (`right`) or ⇧⌘D with a page in front: its tab's move, or
    /// nothing where it cannot move so. Whether a page was in front.
    pub(super) fn split_page_in_front(&mut self, view: View, right: bool) -> bool {
        let Some(front) = self.page_front() else { return false };
        match front {
            // A review takes the whole width; below a Terminal stands no file.
            PageFront::Document(_, true) => {}
            PageFront::Document(key, false) => {
                if right && self.bar.as_ref().is_some_and(Bar::can_dock_file) {
                    self.move_document(view, key, true);
                }
            }
            PageFront::Browser(key) => {
                let to = if right { To::Right } else { To::Bottom };
                let Some(bar) = &mut self.bar else { return true };
                let moves = bar.tab_moves(key);
                if (if right { moves.right } else { moves.bottom }).is_ok() {
                    let (requests, shown) = bar.move_tab(key, to);
                    for request in requests {
                        let _ = self.requests.send((request, None));
                    }
                    if let Some(id) = shown {
                        self.look_at(view, id);
                    }
                }
            }
        }
        view.request_frame();
        true
    }

    /// The Panes menu says what ⌘D and ⇧⌘D will do: with a page in front,
    /// the tab's move.
    pub(super) fn title_splits(&mut self, view: View) {
        let page = self.page_front().is_some();
        if self.split_titled == page {
            return;
        }
        self.split_titled = page;
        let (right, down) = if page { ("Move to Right Split", "Move to Bottom Split") } else { ("Split Right", "Split Down") };
        let _ = view.retitle(Command::NewPaneRight as isize, right);
        let _ = view.retitle(Command::NewPaneBelow as isize, down);
    }
}
