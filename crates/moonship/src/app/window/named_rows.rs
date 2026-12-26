//! The rows under the list, as the window tells them their first use: a
//! page was opened, or there is something of its own to show.
use super::*;
use crate::app::sidebar::named::{Page, keep_used};

impl Viewer {
    /// Takes the first use of a page where it comes: the page is open, a
    /// workspace of a connected computer has a pull request, by the marks of
    /// its list or in the right panel, or the one in front has a scheduled task. The
    /// window knows all of it anyway, and asks nobody.
    pub(super) fn tend_named_rows(&mut self, view: View) {
        if self.bar.is_none() {
            return;
        }
        let marked = self.pull_bars().any(|(_, bar, _)| !bar.pulls.is_empty());
        // A page that still waits for its projects may not open after all.
        let pulls = self.pulls_page.as_ref().is_some_and(|page| !page.waits) || self.pull_page.is_some() || marked || self.shipping.has_pull();
        let tasks = self.tasks_page.is_some() || self.task_rows.rows().is_some_and(|rows| !rows.is_empty());
        for (page, used) in [(Page::PullRequests, pulls), (Page::Tasks, tasks)] {
            if used {
                self.page_used(view, page);
            }
        }
    }

    /// The page was used: its row stands from here on, in every window to
    /// come, unless it is hidden by hand.
    pub(super) fn page_used(&mut self, view: View, page: Page) {
        let Some(bar) = self.bar.as_mut().filter(|bar| !bar.named.used[page as usize]) else { return };
        bar.named.used[page as usize] = true;
        if let Some(card) = &mut self.screen {
            card.used = bar.named.used;
        }
        keep_used(page);
        self.place();
        view.request_frame();
    }
}
