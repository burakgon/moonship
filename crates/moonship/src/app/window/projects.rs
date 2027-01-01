//! A project operation stays on its original connection. If the user
//! switches jobs in the meantime, a late reply must not steal focus.
use super::*;
mod opening;
pub(super) use opening::{Opening, SHOW_AFTER, Shortcut};

#[derive(Default)]
pub(super) struct ProjectActions {
    pub(super) startup: Option<Connection>,
    pub(super) pressed_launch: Option<Opening>,
    opening: Option<Opening>,
    /// What was sent to agents that slept and goes on by itself, while the
    /// person does something else: into its field, once each has that.
    waiting: Vec<Opening>,
    failure: Option<String>,
    /// Where that is about a computer that was waited for: what it was waited
    /// for with, for the button that tries it again.
    pub(super) again: Option<(String, computers::Then)>,
    /// Where it is about a list of projects that does not read: the ways to go
    /// on without that.
    recover: crate::app::projects::Recover,
    /// The answer to one of them that was pressed, and of which computer.
    recovering: Option<(String, mpsc::Receiver<Result<String, String>>)>,
}

impl Viewer {
    /// Says why the projects of the computer in front are not known, with what
    /// can be done about a list that does not read.
    pub(super) fn say_unread(&mut self, view: View) {
        let Some((why, recover)) = self.bar.as_ref().and_then(|bar| Some((bar.projects.error.clone()?, bar.projects.recover))) else { return };
        self.opening_failed(view, &why);
        self.project_actions.recover = recover;
    }

    /// Goes on without the list of `computer` that does not read, as the person
    /// chose. What came of it that computer tells everybody, as it stands there
    /// from then on.
    pub(super) fn recover_projects(&mut self, view: View, computer: String, new: bool) {
        let Some(route) = self.route_of(&computer).filter(|_| self.project_actions.recovering.is_none()) else { return };
        let (tx, answer) = mpsc::channel();
        let waker = view.waker();
        let asking = std::thread::Builder::new().name("recover-projects".into()).spawn(move || {
            if tx.send(crate::app::projects::request(&route, &["recover", if new { "new" } else { "copy" }])).is_ok() {
                waker.wake();
            }
        });
        match asking {
            Ok(_) => self.project_actions.recovering = Some((computer, answer)),
            Err(_) => self.opening_failed(view, crate::projects::CHECK),
        }
    }

    /// Takes what came of it.
    pub(super) fn tend_recovering(&mut self, view: View) {
        let told = match self.project_actions.recovering.as_ref().map(|(_, answer)| answer.try_recv()) {
            None | Some(Err(mpsc::TryRecvError::Empty)) => return,
            Some(told) => told.unwrap_or_else(|_| Err(crate::projects::CHECK.into())),
        };
        let Some((computer, _)) = self.project_actions.recovering.take() else { return };
        match told {
            Ok(_) => {
                // Where that is what stands there.
                if std::mem::take(&mut self.project_actions.recover).any() {
                    self.project_actions.failure = None;
                }
                if let Some(projects) = self.projects_of_mut(&computer) {
                    projects.refresh();
                }
                view.waker().wake();
            }
            Err(why) => self.opening_failed(view, &why),
        }
        view.request_frame();
    }

    /// A new library opens no shell: the page new work starts on stands
    /// there, asking for a folder, and ⌘T opens one. Until the list is
    /// known, nothing is shown in its place.
    pub(super) fn settle_startup(&mut self, _view: View) {
        let Some(original) = self.project_actions.startup.as_ref() else {
            return;
        };
        let Some(bar) = &self.bar else { return };
        if !original.same(&self.connection)
            || original.retired()
            || original.stale()
            || bar.focus().is_some()
            || self.project_actions.opening.is_some()
            || !bar.projects.busy()
        {
            self.project_actions.startup = None;
        }
    }
}
