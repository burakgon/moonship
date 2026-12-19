//! The pull requests of the workspaces in the window: their marks in the
//! list and in Search, read from the computer in front now and then, and
//! an alert when one fails its checks, gets a review, comes to conflict
//! with its base or is merged, as for an agent that needs the person.
use super::*;
use crate::app::alerts::{Alert, Sound};

impl Viewer {
    /// Takes what the computer said of its pull requests and asks again
    /// when it is due.
    pub(super) fn tend_pull_marks(&mut self, view: View) {
        if let Some((route, marks, news)) = self.pull_marks.take()
            && route.same(&self.connection)
            && let Some(bar) = &mut self.bar
        {
            if bar.pulls != marks {
                bar.pulls = marks;
                view.request_frame();
            }
            for (workspace, mark) in news {
                self.pull_alert(view, &workspace, &mark);
            }
        }
        if self.bar.as_ref().is_some_and(|bar| bar.projects.pulls) && !self.connection.stale() {
            self.pull_marks.ask(view, &self.connection);
        }
    }

    /// An alert of a change: a notification while the window is away, else
    /// the sound an agent's would make.
    fn pull_alert(&mut self, view: View, workspace: &str, mark: &crate::app::pull_marks::Mark) {
        let Some(bar) = &self.bar else { return };
        let name = bar.projects.workspaces.iter().find(|ws| ws.id == workspace).map_or_else(|| "A workspace".to_owned(), |ws| ws.name.clone());
        let Some((title, body)) = mark.alert(&name) else { return };
        let sound = match mark.what.as_str() {
            "failing" | "conflict" => Sound::Error,
            "merged" => Sound::Done,
            _ => Sound::Blocked,
        };
        let terminal = bar.projects.workspaces.iter().find(|ws| ws.id == workspace).and_then(|ws| ws.terminals.first().copied());
        self.pull_marks.told.push(format!("{title} | {}", body.replace('\n', " | ")));
        let excess = self.pull_marks.told.len().saturating_sub(8);
        self.pull_marks.told.drain(..excess);
        if !self.in_front(view) && self.notifications.available() && matches!(self.notifications.auth(), Some(Auth::Granted)) {
            let file = format!("{}.wav", sound.name());
            let sound = if !self.settings.sounds {
                notify::Sound::None
            } else if notify::bundle_has_resource(&file) {
                notify::Sound::Named(&file)
            } else {
                notify::Sound::Default
            };
            self.next_notification += 1;
            let identifier = format!("moonship-pull-{workspace}-{}", self.next_notification);
            // A press on it shows the workspace, as one of its agent's does.
            let token = terminal.filter(|_| !self.connection.remote()).unwrap_or(u32::MAX - self.next_notification as u32);
            self.notifications.post(&identifier, token, &title, &body, sound);
            if let Some(id) = terminal {
                let route = self.connection.clone();
                self.delivered.entry(token).or_insert_with(|| Delivered { route, terminal: id, identifiers: Vec::new() }).identifiers.push(identifier);
            }
            return;
        }
        if self.settings.sounds {
            if self.control {
                self.sounded.push((Alert { sound, ids: terminal.into_iter().collect() }, SystemTime::now()));
            } else {
                self.player.play_at(sound, 100);
            }
        }
    }

    /// What the seam says of them.
    pub(super) fn describe_pull_marks(&self) -> String {
        let mut out = String::new();
        if let Some(bar) = &self.bar {
            let mut marks: Vec<_> = bar.pulls.iter().collect();
            marks.sort_by_key(|(workspace, _)| workspace.as_str());
            for (workspace, mark) in marks {
                out += &format!("pr-mark {workspace} #{} {} {}\n", mark.number, mark.state, mark.words().replace(' ', "_"));
            }
        }
        for told in &self.pull_marks.told {
            out += &format!("pr-alert {told}\n");
        }
        out
    }
}
