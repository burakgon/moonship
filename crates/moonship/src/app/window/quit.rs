//! What a quit would lose, for it to be asked about first: files that are
//! not saved, and what was written on a page and not sent. What stands in a
//! chat's field is kept, and is there again in the next window.
use super::*;
use crate::app::files::Files;
use crate::app::question::Tone;
use crate::app::windows::Loose;

impl Viewer {
    /// How many open files have changes that are not saved. Those of a
    /// repository that was taken out of its project were told of then, and
    /// are kept until it is back.
    pub(super) fn unsaved_files(&self) -> usize {
        self.unsaved(|_| true)
    }

    /// The same, of those that close with the rows that go: those of the rows'
    /// folders, each with its repositories', but for a folder that a row which
    /// stays has too.
    pub(super) fn unsaved_in(&self, route: &Connection, folders: &[String], goes: impl Fn(&str) -> bool) -> usize {
        self.unsaved(|file| file.connection.same(route) && folders.contains(&file.folder) && !self.stays_in(route, &file.folder, &goes))
    }

    fn unsaved(&self, of: impl Fn(&Files) -> bool) -> usize {
        let front = self.files.as_deref().into_iter();
        front.chain(self.editors.files()).filter(|file| file.unsaved() && of(file) && !self.waits_for_repository(file)).count()
    }

    /// Closes what was open of folders that are gone.
    pub(super) fn forget_documents(&mut self, route: &Connection, folders: &[String]) {
        for folder in folders {
            self.files.take_if(|file| file.connection.same(route) && file.folder == *folder);
            self.changes.take_if(|changes| changes.connection.same(route) && changes.home.folder == *folder);
            self.editors.forget(route, folder);
        }
    }

    /// Whether something written on the page of a pull request is not sent,
    /// with the page in front, behind its tab or closed a while ago.
    pub(super) fn unsent_pulls(&self) -> bool {
        self.pulls_unsent(|_, _| true)
    }

    /// The same, of the workspaces still there, and of a repository that was
    /// taken out of one and has its page again once it is back: what is kept
    /// for one that left the list is on no page to be sent from, and would
    /// hold an update up for good.
    pub(super) fn unsent_pulls_listed(&self) -> bool {
        self.pulls_unsent(|computer, workspace| self.has(computer, |bar| bar.keeps(workspace) || bar.projects.waits_out(workspace)))
    }

    /// What is not saved or not sent here in each repository.
    pub(super) fn loose(&self) -> Vec<Loose> {
        let files = self.files.as_deref().into_iter().chain(self.editors.files()).filter(|file| file.unsaved());
        let files = files.filter_map(|file| Some(Loose { computer: file.connection.name().to_owned(), of: file.stand().workspace?, words: None }));
        let pages = self.pull_page.iter().chain(&self.pull_pages).filter_map(|page| {
            Some(Loose { computer: page.connection.name().to_owned(), of: page.id.clone(), words: Some(page.not_sent()?) })
        });
        files.chain(pages).collect()
    }

    /// The same of one repository in all windows, in words.
    pub(super) fn unsaved_there(&self, view: View, computer: &str, id: &str) -> String {
        let there: Vec<Loose> = self.all_at_stake(view).loose.into_iter().filter(|one| one.computer == computer && one.of == id).collect();
        let files = super::upkeep::unsaved_files(there.iter().filter(|one| one.words.is_none()).count());
        files.map(|(_, says)| says).into_iter().chain(there.into_iter().filter_map(|one| one.words)).collect::<Vec<_>>().join(" ")
    }

    fn pulls_unsent(&self, of: impl Fn(&str, &str) -> bool) -> bool {
        self.pull_page.iter().chain(&self.pull_pages).any(|page| page.unsent() && of(page.connection.name(), &page.id))
    }

    /// Whether a new task is written and not made, in the form or left for
    /// New Task to bring back.
    pub(super) fn unmade_tasks(&self) -> bool {
        self.tasks_unmade(|_| true)
    }

    /// The same, of the computers still in the list.
    pub(super) fn unmade_tasks_listed(&self) -> bool {
        self.tasks_unmade(|computer| self.has(computer, |_| true))
    }

    fn tasks_unmade(&self, of: impl Fn(&str) -> bool) -> bool {
        self.tasks_page.as_ref().is_some_and(|page| page.unmade()) || crate::app::tasks_page::unmade(of)
    }

    /// What was written on the page of the MCP servers and is kept nowhere,
    /// and what is on its way to be kept.
    pub(super) fn mcp_costs(&self) -> Vec<(Tone, String)> {
        let unkept = self.mcp_page.unkept(|_| true);
        let mut lines = Vec::new();
        if unkept.form {
            lines.push((Tone::Lost, "An MCP server you did not add is lost.".to_owned()));
        }
        match unkept.servers.as_slice() {
            [] => {}
            [one] => lines.push((Tone::Lost, format!("A change to the MCP server {one} that was not saved is lost."))),
            many => lines.push((Tone::Lost, format!("Changes to the MCP servers {} that were not saved are lost.", crate::versions::and(many)))),
        }
        if unkept.going {
            lines.push((Tone::Busy, "A change to your MCP servers is still being saved.".to_owned()));
        }
        lines
    }

    /// Whether there is any of it, of the computers still in the list.
    pub(super) fn unkept_servers_listed(&self) -> bool {
        self.mcp_page.unkept(|computer| self.has(computer, |_| true)) != Default::default()
    }

    /// Whether a computer is there and its list has what `has` looks for.
    fn has(&self, computer: &str, has: impl Fn(&Bar) -> bool) -> bool {
        if computer == self.connection.name() {
            return self.bar.as_ref().is_some_and(has);
        }
        self.fleet.every_bar().any(|(name, _, bar, _)| name == computer && has(bar))
    }
}
