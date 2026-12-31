//! ⌘D and ⇧⌘D with a page in front (0.31): a file or a pull request does what
//! its tab's "Move to Right Split" does, and the browser stands beside the
//! session, at its right or below it; never a split of a Terminal that is not
//! in front. The Panes menu calls them so while such a page is in front.
use super::*;
use crate::app::menus::Command;

/// What the two commands are called now.
pub(super) type Titles = (&'static str, &'static str);
pub(super) const SPLITS: Titles = ("Split Right", "Split Down");

/// What stands in front in place of a Terminal.
enum PageFront {
    /// A file's or a pull request's tab, by its key; a review's.
    Document(u64, bool),
    Browser,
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
        // Beside a session it is in a split already: the session's split goes on
        // as ever.
        (bar.browsers.active.is_some() && !bar.browser_is_beside()).then_some(PageFront::Browser)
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
            // Where it fills the window it goes back to its place so.
            PageFront::Browser => {
                self.unfill(view);
                if self.bar.as_ref().is_some_and(Bar::can_stand_beside) {
                    self.stand_browser(view, true, Some(if right { Side::Right } else { Side::Down }));
                }
            }
        }
        view.request_frame();
        true
    }

    /// The Panes menu says what ⌘D and ⇧⌘D will do: with a page in front,
    /// the tab's move, or the browser's.
    pub(super) fn title_splits(&mut self, view: View) {
        let titles = match self.page_front() {
            Some(PageFront::Document(..)) => ("Move to Right Split", "Move to Bottom Split"),
            Some(PageFront::Browser) => ("Show Browser Beside", "Show Browser Below"),
            None => SPLITS,
        };
        if std::mem::replace(&mut self.split_titled, titles) == titles {
            return;
        }
        let _ = view.retitle(Command::NewPaneRight as isize, titles.0);
        let _ = view.retitle(Command::NewPaneBelow as isize, titles.1);
    }
}
