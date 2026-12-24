//! The pull requests of the workspaces in the window: their marks in the
//! list and in Search, read from the computer in front now and then, and
//! what changed when one fails its checks, gets a review, comes to
//! conflict with its base or is merged, which the watcher posts into the
//! bell's list of its computer for every window to ring.
use super::*;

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
                self.pull_alert(&workspace, &mark);
            }
        }
        if self.bar.as_ref().is_some_and(|bar| bar.projects.pulls) && !self.connection.stale() {
            self.pull_marks.ask(view, &self.connection);
        }
    }

    /// What the change says, for the seam. It rings nothing here: the
    /// watcher posts it into the bell's list of its computer, which this
    /// window rings as the person's settings for pull requests say.
    fn pull_alert(&mut self, workspace: &str, mark: &crate::app::pull_marks::Mark) {
        let Some(bar) = &self.bar else { return };
        let row = bar.projects.row_of(workspace);
        let name = row.map_or_else(|| "A workspace".to_owned(), |ws| ws.name.clone());
        let Some((title, body)) = mark.alert(&name, row.and_then(|ws| ws.name_of(workspace))) else { return };
        self.pull_marks.told.push(format!("{title} | {}", body.replace('\n', " | ")));
        let excess = self.pull_marks.told.len().saturating_sub(8);
        self.pull_marks.told.drain(..excess);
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
