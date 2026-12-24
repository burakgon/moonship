//! What a conversation of Codex's works in beside its own folder. Where its
//! project has several repositories, the folders of the others: Codex's
//! server is told them as the conversation begins and as a copy of it is
//! made, which has none otherwise. One that is opened again has them from
//! Codex's record. Where it lacks one, as of a repository that joined the
//! project since, the next turn says them all: while others are on the
//! conversation, Codex passes over any other word of that (0.180).

use super::{Holder, Joined};
use crate::agents::folders::Folders;
use crate::chat::js::J;
use std::path::Path;

/// The folders, as Codex's server names them: whole paths, its own first.
const ROOTS: &str = "runtimeWorkspaceRoots";

#[derive(Debug, Default)]
pub(super) struct Workspace {
    /// The folders it has, as Codex told last or took with a turn.
    has: Vec<String>,
    /// Those that go with a turn Codex has not answered, by its request.
    given: Option<(u64, Vec<String>)>,
    /// This Codex takes none.
    refused: bool,
}

impl Joined {
    /// The project's repositories that Codex may have: in a chat of its own
    /// none that nobody said yes to.
    fn repositories(&self) -> Folders {
        match &self.holder {
            Holder::Chat(own) => own.gate.folders(),
            Holder::Terminal { .. } => Folders::of(Path::new(&self.folder)),
        }
    }

    /// All its folders, its own first: those it has, and those of the
    /// project's other repositories.
    fn roots(&self) -> Vec<String> {
        let (folders, mut all) = (self.repositories(), vec![self.folder.clone()]);
        for folder in self.workspace.has.iter().map(String::as_str).chain(folders.others()) {
            if !all.iter().any(|one| one == folder) {
                all.push(folder.to_owned());
            }
        }
        all
    }

    /// `params`, which begin a conversation or make a copy of this one, with
    /// its folders where it is to have more than its own.
    pub(super) fn with_roots(&self, params: J) -> J {
        let roots = self.roots();
        if roots.len() < 2 || self.workspace.refused { params } else { params.with(ROOTS, named(&roots)) }
    }

    /// The folders for the turn that `params` begin, if the conversation
    /// lacks one.
    pub(super) fn give_roots(&self, params: &mut J) -> Option<Vec<String>> {
        let lacks = self.repositories().others().any(|folder| !self.workspace.has.iter().any(|has| has == folder));
        let roots = (lacks && !self.workspace.refused).then(|| self.roots())?;
        params.set(ROOTS, named(&roots));
        Some(roots)
    }

    /// `roots` went with the turn of `request`.
    pub(super) fn gave_roots(&mut self, request: u64, roots: Vec<String>) {
        self.workspace.given = Some((request, roots));
    }

    /// Codex took the turn of `request`, or not, and what went with it.
    pub(super) fn answered_roots(&mut self, request: u64, taken: bool) {
        if let Some((_, roots)) = self.workspace.given.take_if(|(of, _)| *of == request).filter(|_| taken) {
            self.workspace.has = roots;
        }
    }

    /// Whether `why` is that this Codex takes no folders: what it was asked
    /// goes again without them, and the chat says what that means.
    pub(super) fn refuses_roots(&mut self, why: &str) -> bool {
        if self.workspace.refused || !why.contains(ROOTS) {
            return false;
        }
        self.workspace.refused = true;
        if let Some(others) = self.repositories().named() {
            self.note("folders", "plain", &format!("This Codex works in one folder. It may ask before it changes files in {others}."));
        }
        true
    }

    /// What `settings`, as Codex tells them, say of its folders.
    pub(super) fn workspace_told(&mut self, settings: &J) {
        if let Some(J::Arr(roots)) = settings.get(ROOTS) {
            self.workspace.has = roots.iter().filter_map(J::as_str).map(str::to_owned).collect();
        }
    }
}

fn named(roots: &[String]) -> J {
    J::Arr(roots.iter().map(|root| J::from(root.as_str())).collect())
}

#[cfg(test)]
mod tests;
