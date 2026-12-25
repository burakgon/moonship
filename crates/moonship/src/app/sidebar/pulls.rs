//! The pull requests of a workspace, as the list, Search and the menus have
//! them: where its project has several repositories each has its own, and the
//! row shows the one that wants a look most.
use super::*;
use crate::app::projects::Workspace;
use crate::app::pull_marks::{Mark, called};
use crate::app::text_field::visible;
use crate::app::tidy::Of;
use crate::notifications::Read;

impl Bar {
    /// Each with the id of the repository it is of, and that one's name where
    /// there are several, in the project's order.
    pub fn pulls_of<'a>(&'a self, ws: &'a Workspace) -> impl Iterator<Item = (&'a str, Option<&'a str>, &'a Mark)> {
        ws.each().filter_map(|(id, name)| Some((id, name, self.pulls.get(id).filter(|mark| mark.number > 0)?)))
    }

    /// The one its row shows.
    pub(super) fn pull_shown(&self, workspace: &str) -> Option<&Mark> {
        match self.projects.find(workspace) {
            Some(ws) => self.pulls_of(ws).map(|(.., mark)| mark).min_by_key(|mark| mark.wants()),
            None => self.pulls.get(workspace),
        }
    }

    /// Of a workspace with several repositories all of them, under its name:
    /// "web #12 Open · server #8 Checks failing".
    pub(super) fn pulls_told(&self, workspace: &str) -> Option<String> {
        let ws = self.projects.find(workspace).filter(|ws| ws.several())?;
        let told: Vec<String> = self.pulls_of(ws).map(|(_, of, mark)| format!("{} {}", called(of.map(visible).as_deref(), mark.number), mark.words())).collect();
        (!told.is_empty()).then(|| told.join(" · "))
    }

    /// The workspace that news of a pull request are of, and the pull request.
    /// Where the project has several repositories the words begin with the name
    /// of the one they are of: news of the first go by the row's own id, of
    /// any other by its own.
    pub fn news_of<'a>(&'a self, n: &'a Read) -> Of<'a> {
        let mark = |id: &str| self.pulls.get(id);
        let Some(ws) = self.projects.row_of(&n.workspace) else { return Of { mark: mark(&n.workspace), ..Of::unknown(n) } };
        let of = Of { mark: mark(&n.workspace), workspace: &ws.name, project: &ws.project, ..Of::unknown(n) };
        let words = |name: &str| n.body.strip_prefix(name)?.strip_prefix(": ");
        let there = &ws.repositories;
        let own = there.iter().find(|one| one.id == n.workspace && ws.id != one.id);
        let named = || there.iter().filter(|one| words(&one.name).is_some()).max_by_key(|one| one.name.len());
        let linked = || there.iter().find(|one| mark(&one.id).is_some_and(|mark| mark.url == n.link));
        let Some(one) = own.or_else(named).or_else(linked) else { return of };
        Of { mark: mark(&one.id), repository: ws.several().then_some(&*one.short), words: words(&one.name).unwrap_or(&n.body), ..of }
    }

    /// The pull request that View › Pull Request shows of a workspace: that
    /// of the repository `chosen` in Changes, where it has one, else the one
    /// that wants a look most. Its repository's id, and its number and
    /// address, or 0 for whatever that one's branch has.
    pub fn pull_to_show(&self, ws: &Workspace, chosen: Option<&str>) -> (String, u64, String) {
        let own = chosen.filter(|id| ws.holds(id));
        let its = own.and_then(|id| self.pulls_of(ws).find(|(of, ..)| *of == id));
        match its.or_else(|| self.pulls_of(ws).min_by_key(|(.., mark)| mark.wants())) {
            Some((id, _, mark)) => (id.to_owned(), mark.number, mark.url.clone()),
            None => (own.or_else(|| ws.each().next().map(|(id, _)| id)).unwrap_or(&ws.id).to_owned(), 0, String::new()),
        }
    }
}
