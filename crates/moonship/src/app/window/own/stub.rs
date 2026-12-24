//! How a window of its own is opened and closed by what a person chooses.
use super::*;

impl Viewer {
    pub(in crate::app::window) fn open_window(&mut self, view: View, computer: &str, holds: Holds) {
        match windows::with(computer, &holds) {
            Some(there) => windows::bring_forward(there, self.control),
            None => {
                if let Err(reason) = self.open_own(view, holds) {
                    self.toast_failed(view, format!("Could not open a window: {reason}"));
                }
            }
        }
    }

    pub(in crate::app::window) fn close_window(&mut self, view: View) {
        self.close_own(view);
    }

    pub(in crate::app::window) fn open_in_main(&mut self, view: View, computer: &str, holds: &Holds) {
        if let Some(there) = windows::with(computer, holds) {
            let _ = windows::tell(there, Word::Say("quit".into()));
        }
        self.show_main(view);
    }

    pub(in crate::app::window) fn show_main(&mut self, _view: View) {
        if let Some(main) = windows::with("", &Holds::Everything) {
            windows::bring_forward(main, self.control);
        }
    }
}
