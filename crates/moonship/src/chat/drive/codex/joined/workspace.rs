//! What a conversation of Codex's works in beside its own folder. Where its
//! project has several repositories, the folders of the others: Codex's
//! server is told them as the conversation begins and as a copy of it is
//! made, which has none otherwise. One that is opened again has them from
//! Codex's record. Where it lacks one, as of a repository that joined the
//! project since, the next turn says them all: while others are on the
//! conversation, Codex passes over any other word of that (0.180). And what
//! the person's own settings add to Codex's sandbox, which the name of an
//! access chosen here would take away.

use super::{For, Holder, Joined};
use crate::agents::folders::Folders;
use crate::chat::drive::joins::Had;
use crate::chat::js::J;
use std::path::Path;

/// The folders, as Codex's server names them: whole paths, its own first.
const ROOTS: &str = "runtimeWorkspaceRoots";
/// The sandbox in which Codex writes in them, and asks beyond.
const WRITES: &str = "workspaceWrite";
/// What it may have beside its kind, as Codex's settings name it and as a
/// turn does.
const SANDBOX: [(&str, &str); 4] = [("writable_roots", "writableRoots"), ("network_access", "networkAccess"), ("exclude_tmpdir_env_var", "excludeTmpdirEnvVar"), ("exclude_slash_tmp", "excludeSlashTmp")];

#[derive(Debug, Default)]
pub(super) struct Workspace {
    /// The project's repositories that the conversation has, as its last
    /// message went.
    had: Had,
    /// The folders it has, as Codex told last or took with a turn.
    has: Vec<String>,
    /// Those that go with a turn Codex has not answered, by its request.
    given: Option<(u64, Vec<String>)>,
    /// This Codex takes none.
    refused: bool,
    /// What its sandbox has beside its kind, as Codex told last of one in
    /// which it writes, else as the person's settings have it.
    sandbox: Option<J>,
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

    /// What the chat's `head` says of the project's repositories: of one
    /// kept nowhere, those there are now.
    pub fn knows(&mut self, head: &J) {
        self.workspace.had = match &self.holder {
            Holder::Chat(own) => Had::new(own.gate.all()),
            Holder::Terminal { .. } => Had::new(&self.repositories()),
        };
        self.workspace.had.knows(head);
    }

    /// As the message of `uuid` begins a turn: what the chat says above it of
    /// the repositories that joined the project since the last. Codex tells
    /// its model the folders that come with the turn, but not what they are:
    /// our words of them go before it, as nobody's message.
    pub(super) fn of_repositories(&mut self, uuid: &str) {
        // Those that go with a message before this one are said with that.
        if self.workspace.given.is_some() {
            return;
        }
        let now = self.repositories();
        // Codex tells its own folder too, where it tells any.
        if !self.workspace.has.is_empty() && !self.workspace.refused {
            let lacks: Vec<&str> = now.others().filter(|other| !self.workspace.has.iter().any(|has| has == other)).collect();
            self.workspace.had.without(|folder| lacks.contains(&folder));
        }
        let Some(news) = self.workspace.had.news(&now) else { return };
        let says = if self.workspace.refused { news.joined.told_only("Codex") } else { news.joined.joined("Codex") };
        if says.is_some() {
            let words = J::obj().with("type", "input_text").with("text", now.words().unwrap_or_default());
            let message = J::obj().with("type", "message").with("role", "developer").with("content", J::Arr(vec![words]));
            let params = self.thread().with("items", J::Arr(vec![message]));
            self.call("thread/inject_items", params, For::Rest);
        }
        if let Some(message) = self.out.id(uuid) {
            self.events.extend(news.events(&message, says, None));
        }
    }

    /// All its folders, its own first: those it has, and those of the
    /// project's other repositories. One that was taken to another folder has
    /// left those of before.
    fn roots(&self) -> Vec<String> {
        let (folders, mut all) = (self.repositories(), vec![self.folder.clone()]);
        let has = if self.lags { &[] } else { &self.workspace.has[..] };
        for folder in has.iter().map(String::as_str).chain(folders.others()) {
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
        let lacks = self.lags || self.repositories().others().any(|folder| !self.workspace.has.iter().any(|has| has == folder));
        let roots = (lacks && !self.workspace.refused).then(|| self.roots())?;
        params.set(ROOTS, named(&roots));
        Some(roots)
    }

    /// `roots` went with the turn of `request`.
    pub(super) fn gave_roots(&mut self, request: u64, roots: Vec<String>) {
        self.workspace.given = Some((request, roots));
    }

    /// The server is joined anew: nobody tells what became of a turn that was
    /// on its way.
    pub(super) fn roots_unanswered(&mut self) {
        self.workspace.given = None;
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

    /// What `settings`, as Codex tells them, say of its folders and of a
    /// sandbox in which it writes: there those of the project's other
    /// repositories are not the person's own.
    pub(super) fn workspace_told(&mut self, settings: &J) {
        if let Some(J::Arr(roots)) = settings.get(ROOTS) {
            self.workspace.has = roots.iter().filter_map(J::as_str).map(str::to_owned).collect();
        }
        let sandbox = settings.get("sandboxPolicy").or_else(|| settings.get("sandbox")).filter(|sandbox| sandbox.str("type") == Some(WRITES));
        if let Some(sandbox) = sandbox {
            let ours = self.repositories();
            let theirs = |folder: &str| !ours.others().any(|other| other == folder);
            self.workspace.sandbox = Some(added(sandbox.members().iter().filter(|(name, _)| name != "type").map(|(name, value)| (name.as_str(), value)), theirs));
        }
    }

    /// Whether Codex told of a sandbox in which it writes: else the person's
    /// settings say what such a one has.
    pub(super) fn knows_sandbox(&self) -> bool {
        self.workspace.sandbox.is_some()
    }

    /// What the person's `config` of Codex's adds to that sandbox.
    pub(super) fn workspace_set(&mut self, config: &J) {
        if self.knows_sandbox() {
            return;
        }
        let said = config.get("sandbox_workspace_write").cloned().unwrap_or_default();
        let said: Vec<(&str, J)> = SANDBOX.iter().filter_map(|(theirs, name)| Some((*name, whole(said.get(theirs)?)))).collect();
        self.workspace.sandbox = Some(added(said.iter().map(|(name, value)| (*name, value)), |_| true));
    }

    /// The sandbox of `kind`, as a turn is told it.
    pub(super) fn sandbox(&self, kind: &str) -> J {
        let own = self.workspace.sandbox.as_ref().filter(|_| kind == WRITES);
        own.map_or(&[][..], J::members).iter().fold(J::obj().with("type", kind), |sandbox, (name, value)| sandbox.with(name, value.clone()))
    }
}

fn named(roots: &[String]) -> J {
    J::Arr(roots.iter().map(|root| J::from(root.as_str())).collect())
}

/// What of a sandbox's `members` says more than Codex takes for said where
/// nothing is, of its folders those that `keep` holds for.
fn added<'a>(members: impl Iterator<Item = (&'a str, &'a J)>, keep: impl Fn(&str) -> bool) -> J {
    members.fold(J::obj(), |own, (name, value)| match value {
        J::Null | J::Bool(false) => own,
        J::Arr(all) => {
            let kept: Vec<J> = all.iter().filter(|one| one.as_str().is_none_or(&keep)).cloned().collect();
            if kept.is_empty() { own } else { own.with(name, J::Arr(kept)) }
        }
        _ => own.with(name, value.clone()),
    })
}

/// A list of folders in Codex's settings as a turn takes it: whole paths.
/// One of another form is relative to where the settings lie.
fn whole(value: &J) -> J {
    let J::Arr(folders) = value else { return value.clone() };
    let home = std::env::var("HOME").unwrap_or_default();
    let folder = |folder: &str| match folder.strip_prefix("~/") {
        Some(rest) if home.starts_with('/') => Some(format!("{home}/{rest}")),
        _ => folder.starts_with('/').then(|| folder.to_owned()),
    };
    J::Arr(folders.iter().filter_map(|one| folder(one.as_str()?)).map(|one| J::from(one.as_str())).collect())
}

#[cfg(test)]
mod tests;
