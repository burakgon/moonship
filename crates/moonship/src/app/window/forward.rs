//! The window's side of bringing this computer's Core forward as the App
//! starts (`crate::forward`): the ask runs on a thread of its own and shows
//! nothing; once the Core runs this version, what the window read of the
//! one before is read anew, so that its words of an older Moonship go.
use super::*;
use crate::forward::Forward;

/// Asks, and tells the window once the Core was handed off. A Core left as
/// it was says why in the log alone.
pub(super) fn ask(forwarded: &AtomicBool, route: &Connection, waker: &Waker) {
    match crate::forward::at_start(|version| route.runs(version)) {
        Forward::Current => {}
        Forward::Left(said) => eprintln!("{said}"),
        Forward::Done(said) => {
            eprintln!("{said}");
            route.runs(&crate::update::Version::current().to_string());
            forwarded.store(true, Ordering::Release);
            waker.wake();
        }
    }
}

impl Viewer {
    /// The Sidebar and the Terminals the next Core tells by itself; what
    /// the window asked of the Core of before and shows still, the changes
    /// of the workspace in front and the pages open, is asked again.
    pub(super) fn read_forward(&mut self, view: View) {
        self.shipping.refresh();
        let waker = view.waker();
        if let Some(page) = &mut self.projects_page {
            page.anew(&waker);
        }
        if let Some(page) = &mut self.tasks_page {
            page.ask(&waker);
        }
        if self.pulls_page.is_some() {
            self.pulls.ask(&waker);
        }
        view.request_frame();
    }
}
