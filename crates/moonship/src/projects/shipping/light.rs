//! What waits in every repository of a row, in one look that asks no
//! server: what changed, what is to be pushed, what Git is in the middle of,
//! and the pull request as this computer last saw it. The chosen one is read
//! whole by `ship` with its own id; this is for the others beside it, and
//! for whether a piece of work is done in all of them.
use super::super::checkout::describe;
use super::super::pulls::Note;
use super::super::repositories::{self, Of, Repository};
use super::super::tools::each;
use super::{merged, quoted};
use crate::review::ship;
use std::os::unix::net::UnixStream;
use std::path::Path;

/// What is said of one without a remote, whose branch has commits.
pub(crate) const ONLY_HERE: &str = "Only on this computer";

/// One repository as it is now.
struct Look {
    progress: ship::Progress,
    paused: ship::Paused,
    /// The pull request of its branch, as it was last seen.
    pull: Option<Note>,
    /// Something is still to be done here.
    left: bool,
    /// Why it cannot be read, or what stands in the way.
    problem: String,
}

impl Look {
    fn at(one: &Repository) -> Self {
        let folder = one.folder.as_str();
        let nothing = |problem: &str| Self { progress: ship::Progress::default(), paused: ship::Paused::default(), pull: None, left: false, problem: problem.into() };
        if !Path::new(folder).is_dir() {
            return nothing("Its folder is not there.");
        }
        let mut progress = match (ship::progress(folder), describe(folder)) {
            (Ok(progress), _) => progress,
            (Err(reason), Some((_, branch))) => ship::Progress::stuck(folder, branch, reason),
            (Err(_), None) => return nothing("There is no Git repository in this folder."),
        };
        let paused = ship::paused(folder);
        if progress.branch.is_empty() {
            progress.branch.clone_from(&paused.branch);
        }
        // Where another branch was checked out since, the note is of that.
        let there = progress.push.as_ref().map_or(&progress.branch, |push| &push.target);
        let pull = Note::read(&one.id).filter(|note| note.number > 0 && note.branch == *there);
        let left = left(one, &progress, &paused, pull.as_ref());
        let problem = match progress.guidance(folder) {
            // Nothing stands in its way, and a person need not add one.
            ship::NO_ORIGIN if progress.remoteless => if progress.changes.files.is_empty() { ONLY_HERE } else { "" },
            why => why,
        };
        Self { problem: problem.to_owned(), progress, paused, pull, left }
    }

    fn json(&self, one: &Repository) -> String {
        let Self { progress, paused, pull, left, problem } = self;
        let changes = &progress.changes;
        let conflicts = match paused.operation {
            Some(_) => paused.unresolved.len(),
            None => changes.files.iter().filter(|change| change.file.status == 'U').count(),
        };
        let pull = pull.as_ref().map_or_else(|| "null".into(), |note| format!(r#"{{"number":{},"state":{},"checks":{},"url":{}}}"#, note.number, quoted(&note.state), quoted(&note.checks), quoted(&note.url)));
        // As the whole read has them: one in conflict cannot be committed.
        let staged = changes.files.iter().filter(|change| change.staged && change.file.status != 'U').count();
        format!(
            concat!(
                r#"{{"id":{},"name":{},"at":{},"folder":{},"branch":{},"files":{},"staged":{},"added":{},"removed":{},"complete":{},"#,
                r#""ahead":{},"behind":{},"conflicts":{},"paused":"{}","pull":{},"left":{},"problem":{}{}}}"#,
            ),
            quoted(&one.id), quoted(&one.name), quoted(&one.at), quoted(&one.folder), quoted(&progress.branch), changes.files.len(), staged, changes.added, changes.removed, changes.complete,
            // What waits to be pushed: nothing where there is nowhere to.
            if progress.remoteless { 0 } else { progress.ahead },
            progress.behind_count, conflicts, paused.operation.map_or("", ship::Operation::word), pull, left, quoted(problem),
            // Its own settings run programs, which wait for a person's yes.
            if progress.reason == ship::UNALLOWED { r#","allow":true"# } else { "" },
        )
    }
}

/// Whether anything is still to be done in a repository: what is not
/// committed, an operation that waits, a pull request that is open, or
/// commits that are neither in the branch it started from nor merged on
/// GitHub. One nobody touched has nothing.
fn left(one: &Repository, p: &ship::Progress, paused: &ship::Paused, pull: Option<&Note>) -> bool {
    if !p.changes.files.is_empty() || paused.operation.is_some() {
        return true;
    }
    if p.head.is_empty() {
        return false;
    }
    if let Some(pull) = pull
        && (pull.head == p.head || matches!(pull.state.as_str(), "open" | "draft"))
    {
        return pull.state != "merged";
    }
    // Where its branch or the start of that cannot be told, it may be.
    let own = if p.base == p.branch { p.ahead > 0 && !p.remoteless } else { p.start.is_empty() || !p.already_in(&one.folder, &p.start) };
    own && merged::tip(&one.id, &one.folder, &p.branch).is_none()
}

/// `ship ID --repositories`.
pub(super) fn read(core: &mut UnixStream, id: &str) -> Result<String, String> {
    let of = repositories::of_id(core, id)?;
    let looks = each(&of.repositories, |one| Look::at(one).json(one));
    // The project's own row tells what else stands in its folder.
    let found = if of.place.is_empty() && of.start == of.root { repositories::beneath(&of.root) } else { Vec::new() };
    let found: Vec<String> = found.iter().filter(|folder| of.repositories.iter().all(|one| one.folder != **folder)).map(|folder| quoted(folder)).collect();
    Ok(format!(r#"{{"version":1,"workspace":{},"repositories":[{}],"found":[{}]}}"#, quoted(id), looks.join(","), found.join(",")))
}

/// What keeps a piece of work from being done while the repository in
/// `folder` is: the others that have something left, by name.
pub(in crate::projects) fn open_beside(of: &Of, folder: &str) -> Option<String> {
    let others: Vec<&Repository> = of.repositories.iter().filter(|one| one.folder != folder).collect();
    let open: Vec<&str> = others.iter().zip(each(&others, |one| Look::at(one).left)).filter_map(|(one, left)| left.then_some(one.name.as_str())).collect();
    match open.as_slice() {
        [] => None,
        [one] => Some(format!("{one} is still open.")),
        [one, two] => Some(format!("{one} and {two} are still open.")),
        more => Some(format!("{} other repositories are still open.", more.len())),
    }
}
