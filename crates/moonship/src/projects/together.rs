//! New work on a branch of its own in several repositories of a project at
//! once: a worktree of each, with one name for all their branches, in one
//! folder of the work's own, where they stand as they stand on the disk. An
//! agent starts in the project's own repository, or above them all where the
//! project's folder has no Git. Names are tried for all of them before
//! anything is made, and where one cannot be made none stays.
use super::creation::{First, Options, creation_slot, made_alone};
use super::repositories::{self, Kept, Of, Repository};
use super::progress::Step;
use super::tools::each;
use super::{bring, exchange, loose, names, settings};
use crate::chat::js::J;
use crate::json::quoted;
use crate::review::workspaces::making::{self, Sought, Unmade};
use crate::review::workspaces::{self, Base, From, Issue, Key, Point, slug};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Instant;

const NOT_THERE: &str = "Its folder is not there.";
/// Why a tick is off where a repository has nothing a branch could begin at.
const NO_COMMIT: &str = "Make the first commit there to start branches.";
const NONE: &str = "Choose a repository for the new branch.";
/// After this many names in the folder of a project the rest are not looked
/// at.
const LOOKED: usize = 10_000;

/// The project a row is of, with every repository it has, and those the row
/// itself has: its worktrees, where it is a piece of work.
pub(super) struct Project {
    pub all: Of,
    pub row: Of,
}

/// A repository that gets a branch: where that starts, and what is there.
struct Part<'a> {
    one: &'a Repository,
    point: Point,
    /// Whether it starts at that very commit, whatever is newer.
    fixed: bool,
    status: &'static str,
    /// Its branches, among which a new name has to be free.
    branches: Vec<String>,
}

impl Project {
    /// Of the row, or the repository, of this id.
    pub fn of(core: &mut UnixStream, id: &str) -> Result<Self, String> {
        let row = repositories::of_id(core, id)?;
        Ok(Self { all: repositories::project(&row.root), row })
    }

    /// Whether a new branch has a folder with worktrees in it. A project of
    /// one repository goes on as it always did.
    pub fn several(&self) -> bool {
        self.all.several()
    }

    /// The project's own repository, in which its agents start: none where
    /// its folder has no Git.
    fn own(&self) -> Option<&Repository> {
        self.all.repositories.first().filter(|one| one.folder == self.all.root)
    }

    fn is_own(&self, one: &Repository) -> bool {
        self.own().is_some_and(|own| own.folder == one.folder)
    }

    /// The repository of this id: its own, or that of the row's worktree.
    pub fn find(&self, id: &str) -> Result<&Repository, String> {
        let source = self.row.repositories.iter().find(|one| one.id == id).map(|one| &one.source);
        self.all.repositories.iter().find(|one| one.id == id || Some(&one.source) == source).filter(|_| !id.is_empty()).ok_or_else(|| repositories::GONE.into())
    }

    /// Where a starting point of it is looked for: in the row's worktree of
    /// it, or in the project.
    fn asked<'a>(&'a self, one: &'a Repository) -> &'a str {
        let mine = self.row.repositories.iter().find(|mine| mine.source == one.source && Path::new(&mine.folder).is_dir());
        mine.map_or(&one.folder, |mine| &mine.folder)
    }

    /// Whether the row is a piece of work with a worktree of it.
    fn at_work(&self, one: &Repository) -> bool {
        !self.row.place.is_empty() && self.row.repositories.iter().any(|mine| mine.source == one.source)
    }

    /// Whether a branch is made in it where nobody says in which: as at the
    /// project's last new branch, and from a piece of work in those it has.
    fn ticked(&self, one: &Repository, kept: &Kept) -> bool {
        self.is_own(one) || if self.row.place.is_empty() { kept.ticked(&one.id) } else { self.at_work(one) }
    }

    /// Those that get a branch, in the project's order, each with where it
    /// starts. Named ones have to be able to; without names, one that is not
    /// is left out, which is said of each in a sentence.
    fn parts(&self, options: &Options<'_>) -> Result<(Vec<Part<'_>>, Vec<String>), String> {
        let kept = repositories::now();
        let named = match &options.repositories {
            None => None,
            Some(ids) => Some(ids.iter().map(|id| self.find(id).map(|one| &one.folder)).collect::<Result<Vec<_>, _>>()?),
        };
        let takes = |one: &&Repository| named.as_ref().map_or_else(|| self.ticked(one, &kept), |named| self.is_own(one) || named.contains(&&one.folder));
        let wanted: Vec<&Repository> = self.all.repositories.iter().filter(takes).collect();
        let mut froms = Vec::new();
        for (id, from) in &options.from {
            let one = self.find(id)?;
            if !wanted.iter().any(|wanted| wanted.folder == one.folder) {
                return Err(format!("{} gets no branch here. Name it in --repositories too.", one.name));
            }
            froms.push((&one.folder, *from));
        }
        let usual = each(&wanted, |one| Point::of(self.asked(one), From::Usual));
        let (mut parts, mut without) = (Vec::new(), Vec::new());
        for (one, point) in wanted.into_iter().zip(usual) {
            match point {
                Ok(point) => parts.push(Part { one, point, fixed: false, status: "local", branches: Vec::new() }),
                Err(issue) if named.is_some() || self.is_own(one) => return Err(format!("{}: {}", one.name, cannot(&one.folder, issue))),
                Err(issue) => without.push((&one.name, cannot(&one.folder, issue))),
            }
        }
        let Some(first) = parts.first() else {
            return Err(without.first().map_or_else(|| NONE.into(), |(name, why)| format!("{name}: {why}")));
        };
        let without = without.iter().map(|(name, why)| format!("No branch was made in {name}. {why}")).collect();
        // An earlier window says where the first one starts, and nothing of
        // the others. Where that is the branch the piece of work it asks from
        // is on, each of them starts from its own there; where it is a
        // commit, from the one it is at.
        let there = if options.commit.is_some() { Some(From::Head) } else { (options.base == Some(first.point.here.key)).then_some(From::Here) };
        let others: Vec<(usize, From<'_>, bool)> = parts
            .iter()
            .enumerate()
            .filter_map(|(at, part)| {
                let own = froms.iter().find(|(folder, _)| **folder == part.one.folder).map(|(_, from)| (*from, false));
                let first = || options.base.map(|key| (From::Key(key), !options.latest)).or(options.commit.map(|hash| (From::Commit(hash), true))).filter(|_| at == 0);
                let (from, fixed) = own.or_else(first).or(there.filter(|_| self.at_work(part.one)).map(|from| (from, false)))?;
                Some((at, from, fixed || matches!(from, From::Commit(_) | From::Head)))
            })
            .collect();
        let found = each(&others, |(at, from, _)| {
            let folder = self.asked(parts[*at].one);
            Point::of(folder, *from).map_err(|issue| {
                let commit = if let From::Commit(hash) = from { workspaces::commit_refused(folder, hash) } else { None };
                format!("{}: {}", parts[*at].one.name, commit.unwrap_or_else(|| issue.message().into()))
            })
        });
        let fixed: Vec<(usize, bool)> = others.iter().map(|(at, _, fixed)| (*at, *fixed)).collect();
        for ((at, fixed), point) in fixed.into_iter().zip(found) {
            (parts[at].point, parts[at].fixed) = (point?, fixed);
        }
        let branches = each(&parts, |part| making::branches(Path::new(&part.one.folder)));
        for (part, branches) in parts.iter_mut().zip(branches) {
            part.branches = branches.map_err(|why| format!("{}: {why}", part.one.name))?;
        }
        Ok((parts, without))
    }

    /// The way of every repository of the project from the folder of a new
    /// piece of work, whether it gets a branch now or joins later.
    fn ways(&self) -> Vec<PathBuf> {
        let folders: Vec<&str> = self.all.repositories.iter().map(|one| one.folder.as_str()).collect();
        // In a folder without Git other names stand beside them.
        let beside = || std::fs::read_dir(&self.all.root).into_iter().flatten().take(LOOKED).flatten().filter_map(|entry| entry.file_name().to_str().map(str::to_lowercase)).collect();
        match self.own() {
            Some(_) => ways(above(&folders).as_deref(), &folders, Vec::new()),
            None => ways(Some(Path::new(&self.all.root)), &folders, beside()),
        }
    }
}

/// Why no branch can start in the repository at `folder`.
fn cannot(folder: &str, issue: Issue) -> &'static str {
    match issue {
        _ if !Path::new(folder).is_dir() => NOT_THERE,
        Issue::NoHistory => NO_COMMIT,
        issue => issue.message(),
    }
}

/// The deepest folder that has all of `folders` inside it: none where that
/// is the home folder or one above it, which holds more than a project.
fn above(folders: &[&str]) -> Option<PathBuf> {
    let inside = |above: &&Path| folders.iter().all(|folder| Path::new(folder).parent().is_some_and(|parent| parent.starts_with(above)));
    let above = Path::new(folders.first()?).ancestors().skip(1).find(inside)?;
    above.to_str().is_some_and(|above| !repositories::above_home(above)).then(|| above.to_path_buf())
}

/// The way of each of `folders` in the folder of a new piece of work: as it
/// stands in `top`. What is not in there stands beside the others by its
/// name, with a number where `taken` has that, and in its outer one where it
/// is inside another.
fn ways(top: Option<&Path>, folders: &[&str], mut taken: Vec<String>) -> Vec<PathBuf> {
    let mut ways: Vec<Option<PathBuf>> = folders.iter().map(|folder| Path::new(folder).strip_prefix(top?).ok().map(Path::to_path_buf).filter(|way| !way.as_os_str().is_empty())).collect();
    let first = |way: &Path| way.iter().next().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    taken.extend(ways.iter().flatten().map(|way| first(way)));
    // An outer one before those in it.
    let mut order: Vec<usize> = (0..folders.len()).filter(|at| ways[*at].is_none()).collect();
    order.sort_by_key(|at| Path::new(folders[*at]).components().count());
    for at in order {
        let folder = Path::new(folders[at]);
        let outer = (0..folders.len()).filter(|other| *other != at && folder.starts_with(folders[*other])).filter_map(|other| Some((folders[other], ways[other].as_ref()?))).max_by_key(|(outer, _)| outer.len());
        let way = match outer.and_then(|(outer, way)| Some(way.join(folder.strip_prefix(outer).ok()?))) {
            Some(inside) => inside,
            None => {
                let name = folder.file_name().map_or_else(|| "repository".into(), |name| name.to_string_lossy().into_owned());
                let free = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name}-{n}") }).find(|name| !taken.contains(&name.to_lowercase())).unwrap_or(name);
                taken.push(free.to_lowercase());
                free.into()
            }
        };
        ways[at] = Some(way);
    }
    ways.into_iter().flatten().collect()
}

/// Said where one has the name already. The project's own repository cannot
/// be left out, nor can the only one.
fn has(name: &str, branch: &str, can_leave: bool) -> String {
    let or = if can_leave { format!(", or untick {name}") } else { String::new() };
    format!("{name} has a branch {branch} already. Write another name{or}.")
}

/// Whether a start was refused for such a name, and nothing was made: another
/// one can be tried. Where a branch of it is left behind in one of the others
/// ([`making::after`]), all that was said is to be read.
pub(crate) fn is_taken(why: &str) -> bool {
    why.contains(" already. Write another name") && !why.contains(" is still in ")
}

/// The Core on this computer knows such a piece of work: asked before
/// anything is made.
fn known(core: &mut UnixStream) -> Result<(), String> {
    exchange(core, false, &["open-created-with"]).map(drop).map_err(|why| if why == super::UNKNOWN { repositories::update("this computer") } else { why })
}

pub(super) fn create(mut core: UnixStream, title: &str, id: &str, options: &Options<'_>, project: &Project) -> Result<String, String> {
    let until = Instant::now() + making::PATIENCE;
    known(&mut core)?;
    let (argv, _) = workspaces::program(options.agent, options.task.filter(|_| !options.alone), &options.choice).map_err(Issue::message)?;
    let first = First { agent: options.agent, executable: if options.agent.is_empty() { "" } else { &argv[0] }, task: options.task, choice: &options.choice };
    let (mut parts, without) = project.parts(options)?;
    let root = project.all.root.as_str();
    for (part, copies) in parts.iter().zip(each(&parts, |part| bring::ready(Path::new(&part.one.folder)))) {
        copies.map_err(|why| format!("{}: {why}", part.one.name))?;
    }
    let ways = project.ways();
    let ways: Vec<&PathBuf> = parts.iter().filter_map(|part| ways.get(project.all.repositories.iter().position(|one| one.folder == part.one.folder)?)).collect();
    let branch_of = |title: &str| options.branch.map_or_else(|| settings::branch_for(root, &slug(title)), str::to_owned);
    // The first that has the branch, in words. Of names that nobody wrote the
    // next one is tried.
    let many = parts.len() > 1;
    let had = |part: &Part<'_>, branch: &str| Some(has(&part.one.name, making::clash(&part.branches, branch)?, many && !project.is_own(part.one)));
    let written = options.branch.is_some() || !title.is_empty();
    if written
        && let Some(first) = names::choices(title, options.task).next()
        && let Some(why) = parts.iter().find_map(|part| had(part, &branch_of(&first)))
    {
        return Err(why);
    }
    let destination = workspaces::ready(root, project.all.repositories.iter().map(|one| one.folder.as_str())).map_err(Issue::message)?;
    super::progress::goes_on(Step::Commit);
    // Each at its newest, but for what was said to be taken as it is.
    let newest = each(&parts, |part| {
        let mut point = part.point.clone();
        (point.begins(!part.fixed, options.with), point)
    });
    for (part, (status, point)) in parts.iter_mut().zip(newest) {
        (part.status, part.point) = (status, point);
    }
    let beside = if project.own().is_none() { loose::of(root) } else { loose::Loose::default() };
    for title in names::choices(title, options.task) {
        let (label, branch) = (slug(&title), branch_of(&title));
        if label.is_empty() {
            return Err(Issue::Invalid.message().into());
        }
        let place = destination.join(&label);
        let at = place.to_str().ok_or(Issue::NoAccess.message())?;
        if parts.iter().any(|part| had(part, &branch).is_some()) {
            continue;
        }
        match creation_slot(&mut core, id, at, &title, &first) {
            Err(Issue::Conflict) => continue,
            other => other.map_err(Issue::message)?,
        }
        if !super::progress::goes_on(Step::Files) {
            return Err("Nothing was made.".into());
        }
        // The folder is the work's from here on.
        match std::fs::DirBuilder::new().mode(0o700).create(&place) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            made => made.map_err(|_| Issue::NoAccess.message())?,
        }
        let mut warnings = without.clone();
        warnings.extend(beside.copy(root, &place).iter().map(|name| format!("{name} could not be copied whole.")));
        let sought: Vec<Sought> = parts.iter().zip(&ways).map(|(part, way)| part.point.sought(&place, place.join(way), &branch)).collect();
        if let Err((at, unmade, kept)) = make(&sought, until) {
            let after = nothing(&place, &branch, &parts, &kept);
            // Somebody made that branch in this moment.
            if unmade == Unmade::Taken {
                parts[at].branches = making::branches(&sought[at].dir).unwrap_or_default();
                match had(&parts[at], &branch) {
                    Some(_) if !written && kept.is_empty() && !place.exists() => continue,
                    Some(why) => return Err(format!("{why} {after}")),
                    None => {}
                }
            }
            let why = match unmade {
                Unmade::Taken => "Files of another repository are in its place.".to_owned(),
                Unmade::Busy => Issue::Busy.message().to_owned(),
                Unmade::Why(why) | Unmade::Left(why) => why,
            };
            return Err(format!("{}: {why} {after}", parts[at].one.name));
        }
        super::progress::goes_on(Step::Copies);
        // What each brings along, into its own worktree.
        let all: Vec<(&Part<'_>, &Sought)> = parts.iter().zip(&sought).collect();
        warnings.extend(each(&all, |(part, sought)| along(&part.one.name, &part.one.folder, &sought.path)).into_iter().flatten());
        // The conversation it is for goes there first.
        if options.alone {
            let own = all.first().filter(|(part, _)| project.is_own(part.one)).and_then(|(_, sought)| sought.path.to_str());
            let others = &all[usize::from(own.is_some())..];
            let part = |(part, sought): &(&Part<'_>, &Sought)| J::obj().with("id", part.one.id.as_str()).with("folder", sought.path.to_string_lossy().into_owned());
            let made = made_alone(id, &title, own.unwrap_or(at), &sought, &warnings.join(" "));
            return Ok(made.with("place", at).with("parts", J::Arr(others.iter().map(part).collect())).text());
        }
        // From here on it is there: what was cancelled before is taken back.
        if !super::progress::goes_on(Step::Agent) {
            let kept = unmake(&sought, &vec![true; sought.len()]);
            return Err(nothing(&place, &branch, &parts, &kept));
        }
        // One word for all of them, where they begin from the same.
        let mut from = parts.iter().map(|part| part.point.called());
        let from = from.next().flatten().filter(|one| from.all(|other| other.as_ref() == Some(one)));
        super::begin::first::says(&mut core, options.agent, &super::begin::first::branch(&branch, at, from.as_ref()));
        // Before its row stands in a list, which says so then.
        if let Some(key) = options.with {
            let own = all.first().filter(|(part, _)| project.is_own(part.one)).and_then(|(_, sought)| sought.path.to_str());
            warnings.extend(super::abreast::note(key, own.unwrap_or(at)).err());
        }
        let opened = open(&mut core, id, project, at, &all, &first, &title);
        let (terminal, row, ids) = match opened {
            Ok(opened) => opened,
            Err(why) if why == super::CHECK => return Err(why),
            Err(why) => {
                let kept = unmake(&sought, &vec![true; sought.len()]);
                return Err(format!("{why} {}", nothing(&place, &branch, &parts, &kept)));
            }
        };
        if options.repositories.is_some() {
            tick(&mut core, project, &parts);
        }
        each(&parts, |part| super::making::note(&part.one.folder));
        if terminal == 0 {
            return Err("Workspace saved. Open it from Projects to retry the terminal.".into());
        }
        let told = parts.iter().zip(&ids).map(|(part, id)| format!(r#"{{"id":{},"name":{},"head":"{}","baseStatus":"{}"}}"#, quoted(id), quoted(&part.one.name), part.point.head, part.status));
        let warning = if warnings.is_empty() { String::new() } else { format!(r#","warning":{}"#, quoted(&warnings.join(" "))) };
        return Ok(format!(
            r#"{{"version":1,"terminal":{terminal},"name":{},"head":"{}","baseStatus":"{}","workspace":{},"repositories":[{}]{warning}}}"#,
            quoted(&title), parts[0].point.head, parts[0].status, quoted(&row), told.collect::<Vec<_>>().join(","),
        ));
    }
    Err(Issue::Conflict.message().into())
}

/// Makes all of them, an outer one before those inside it and else side by
/// side: they are of different repositories. Where one cannot be, those that
/// were made are taken back: which it was, why, and where the new branch
/// stays all the same.
fn make(all: &[Sought], until: Instant) -> Result<(), (usize, Unmade, Vec<usize>)> {
    let mut made = vec![false; all.len()];
    for wave in waves(all) {
        let mut failed = Vec::new();
        for (&at, said) in wave.iter().zip(each(&wave, |&at| making::make(&all[at], until))) {
            match said {
                Ok(()) => made[at] = true,
                Err(why) => failed.push((at, why)),
            }
        }
        let left: Vec<usize> = failed.iter().filter(|(_, why)| matches!(why, Unmade::Left(_))).map(|(at, _)| *at).collect();
        if let Some((at, why)) = failed.into_iter().next() {
            let mut kept = unmake(all, &made);
            kept.extend(left);
            kept.sort_unstable();
            return Err((at, why, kept));
        }
    }
    Ok(())
}

/// Takes back those that were made, one inside another before that one:
/// where the new branch stays all the same.
fn unmake(all: &[Sought], made: &[bool]) -> Vec<usize> {
    let mut kept = Vec::new();
    for wave in waves(all).into_iter().rev() {
        let wave: Vec<usize> = wave.into_iter().filter(|at| made[*at]).collect();
        let stays = each(&wave, |&at| making::unmake(&all[at]));
        kept.extend(wave.iter().zip(stays).filter(|(_, stays)| *stays).map(|(at, _)| *at));
    }
    kept
}

/// Removes the folder of a piece of work that was not to be, and says what
/// of it is there all the same.
fn nothing(place: &Path, branch: &str, parts: &[Part<'_>], kept: &[usize]) -> String {
    let _ = std::fs::remove_dir_all(place);
    let kept: Vec<&str> = kept.iter().map(|at| parts[*at].one.name.as_str()).collect();
    making::after(place, branch, &kept)
}

/// By how many of the others each is inside: those that are in none first.
fn waves(all: &[Sought]) -> Vec<Vec<usize>> {
    let mut waves: Vec<Vec<usize>> = Vec::new();
    for (at, one) in all.iter().enumerate() {
        let depth = all.iter().filter(|other| other.path != one.path && one.path.starts_with(&other.path)).count();
        waves.resize(waves.len().max(depth + 1), Vec::new());
        waves[depth].push(at);
    }
    waves
}

/// The ignored files a repository needs and the folders its settings bring:
/// what did not come along, in sentences.
fn along(name: &str, source: &str, into: &Path) -> Vec<String> {
    let mut said = Vec::new();
    if into.to_str().is_none_or(|into| workspaces::env_files(source, into).is_err()) {
        said.push(format!("Some ignored files of {name} could not be copied. Check its .worktreeinclude."));
    }
    said.extend(bring::along(Path::new(source), into).into_iter().map(|why| format!("{name}: {why}")));
    said
}

/// Has the Core keep the new piece of work and open it: its Terminal, its
/// row's id, and the id each part has.
fn open(core: &mut UnixStream, id: &str, project: &Project, place: &str, all: &[(&Part<'_>, &Sought)], first: &First<'_>, title: &str) -> Result<(u32, String, Vec<String>), String> {
    const NAME: &str = "Its folder has no name Moonship can keep.";
    let own = all.first().filter(|(part, _)| project.is_own(part.one)).map(|(_, sought)| sought);
    let start = own.map_or(Some(place), |own| own.path.to_str()).ok_or(NAME)?;
    let others = &all[usize::from(own.is_some())..];
    let count = others.len().to_string();
    let mut args = vec!["open-created-with", id, start, place, &count];
    for (part, sought) in others {
        args.extend([part.one.id.as_str(), sought.path.to_str().ok_or(NAME)?]);
    }
    args.extend([first.agent, first.executable, title]);
    args.extend(first.told());
    let said = exchange(core, false, &args)?;
    let mut lines = said.split('\n').map(str::to_owned);
    let (terminal, row) = (lines.next().and_then(|n| n.parse().ok()).ok_or(super::CHECK)?, lines.next().ok_or(super::CHECK)?);
    let ids: Vec<String> = own.map(|_| row.clone()).into_iter().chain(lines).collect();
    if ids.len() == all.len() { Ok((terminal, row, ids)) } else { Err(super::CHECK.into()) }
}

/// The next new branch of the project is made in the same ones. One that
/// could not take part now keeps its tick.
fn tick(core: &mut UnixStream, project: &Project, parts: &[Part<'_>]) {
    let kept = repositories::now();
    let left: Vec<&Repository> = project.all.repositories.iter().filter(|one| parts.iter().all(|part| part.one.folder != one.folder) && kept.ticked(&one.id)).collect();
    let cannot = each(&left, |one| Point::of(&one.folder, From::Usual).is_err());
    let keep = left.iter().zip(cannot).filter_map(|(one, cannot)| cannot.then_some(one.id.as_str()));
    let ids: Vec<&str> = parts.iter().filter(|part| !project.is_own(part.one)).map(|part| part.one.id.as_str()).chain(keep).collect();
    let _ = exchange(core, false, &[&["repositories-ticked", &project.all.root], &ids[..]].concat());
}

/// `projects join ROW REPOSITORY [--from KEY]`: one more repository of its
/// project for a piece of work that is there, on a branch of the same name.
/// Nobody but a person asks it: every agent of the work gets the folder.
pub(super) fn join(mut core: UnixStream, row: &str, id: &str, from: Option<Key>) -> Result<String, String> {
    let until = Instant::now() + making::PATIENCE;
    exchange(&mut core, false, &["repository-join"]).map_err(|why| if why == super::UNKNOWN { repositories::update("this computer") } else { why })?;
    // One joining at a time in a piece of work: what another is at now is
    // never taken for one that was cut off, and may be in it already then.
    let _alone = making::Turn::at(place_of(&Project::of(&mut core, row)?.row), until).ok_or(Issue::Busy.message())?;
    let project = Project::of(&mut core, row)?;
    let one = project.find(id)?;
    let work = &project.row;
    if work.start == project.all.root {
        return Err(repositories::ALONE.into());
    }
    if work.repositories.iter().any(|mine| mine.source == one.source) {
        return Err(format!("{} is in this workspace already.", one.name));
    }
    let first = work.repositories.first().ok_or(repositories::ALONE)?;
    let branch = super::checkout::describe(&first.folder).map(|(_, branch)| branch).filter(|branch| !branch.is_empty());
    let branch = branch.ok_or_else(|| format!("No branch is checked out in {}. Switch to one first.", first.name))?;
    let named = |why: &str| format!("{}: {why}", one.name);
    let usual = Point::of(&one.folder, from.map_or(From::Usual, From::Key));
    let mut point = usual.map_err(|issue| named(cannot(&one.folder, issue)))?;
    let (within, path) = beside(work, one).ok_or_else(|| Issue::NoAccess.message().to_owned())?;
    // One that an earlier joining made, of which the Core was not told: the
    // power went then, or the window that made it. It goes on from there.
    let left = making::left(&point.sought(&within, path.clone(), &branch), |folder| in_place(work, folder));
    let there = making::branches(Path::new(&one.folder)).map_err(named)?;
    if let Some(known) = making::clash(&there, &branch).filter(|_| left.is_none()) {
        return Err(format!("{} has a branch {known} already. Rename or delete it there first.", one.name));
    }
    bring::ready(Path::new(&one.folder)).map_err(|why| named(&why))?;
    let was_there = left.is_some();
    let (sought, status) = match left {
        Some(left) => (left, "local"),
        None => {
            let status = point.begins(true, None);
            (point.sought(&within, path, &branch), status)
        }
    };
    let after = |stays: bool| making::after(&sought.path, &branch, &[one.name.as_str()][..usize::from(stays)]);
    if !was_there {
        making::make(&sought, until).map_err(|unmade| match unmade {
            Unmade::Taken => named("This branch or folder already exists. Nothing was made."),
            Unmade::Busy => named(Issue::Busy.message()),
            Unmade::Why(why) => named(&format!("{why} {}", after(false))),
            Unmade::Left(why) => named(&format!("{why} {}", after(true))),
        })?;
    }
    let warnings = along(&one.name, &one.folder, &sought.path);
    let folder = sought.path.to_str().ok_or(Issue::NoAccess.message())?;
    let told = match exchange(&mut core, false, &["repository-join", row, &one.id, folder]) {
        Ok(told) => told,
        // One that was there may have work in it by now: it stays.
        Err(why) if why == super::CHECK || was_there => return Err(why),
        Err(why) => return Err(format!("{why} {}", after(making::unmake(&sought)))),
    };
    super::making::note(&one.folder);
    // Its id in this piece of work, and the tab its setup runs in.
    let (id, terminal) = told.split_once('\n').ok_or(super::CHECK)?;
    let warning = if warnings.is_empty() { String::new() } else { format!(r#","warning":{}"#, quoted(&warnings.join(" "))) };
    Ok(format!(
        r#"{{"version":1,"id":{},"name":{},"folder":{},"branch":{},"head":"{}","baseStatus":"{status}","terminal":{terminal}{warning}}}"#,
        quoted(id), quoted(&one.name), quoted(folder), quoted(&branch), sought.head,
    ))
}

/// The folder of a piece of work: its own, or the worktree that it is.
fn place_of(work: &Of) -> &Path {
    Path::new(if work.place.is_empty() { &work.start } else { &work.place })
}

/// Whether `folder` is where one that joins `work` is made: within it, or
/// beside one that is a worktree by itself, by its name.
fn in_place(work: &Of, folder: &Path) -> bool {
    let place = place_of(work);
    if place.to_str().and_then(super::checkout::describe).is_none() {
        return folder != place && folder.starts_with(place);
    }
    let name = |path: &Path| path.file_name().and_then(|name| name.to_str()).map(|name| format!("{name}-"));
    let after = |begins: String| name(folder).is_some_and(|name| name.len() > begins.len() && name.starts_with(&begins));
    folder.parent() == place.parent() && name(place).is_some_and(after)
}

/// Where a repository that joins `work` goes, and the folder it is made in:
/// where it stands among those the work has as they do in the project, else
/// beside them by its name. A work that is one worktree by itself has none
/// inside it: the new one stands beside that.
fn beside(work: &Of, one: &Repository) -> Option<(PathBuf, PathBuf)> {
    let free = |path: &PathBuf| path.symlink_metadata().is_err();
    let numbered = |within: &Path, name: String| (1..100).map(|n| within.join(if n == 1 { name.clone() } else { format!("{name}-{n}") })).find(|path| free(path));
    let name = Path::new(&one.folder).file_name()?.to_str()?;
    let place = place_of(work);
    if super::checkout::describe(place.to_str()?).is_some() {
        let within = place.parent()?;
        return Some((within.into(), numbered(within, format!("{}-{name}", place.file_name()?.to_str()?))?));
    }
    // The folder of the project's repositories that this one stands for.
    let top = |mine: &Repository| {
        let way = Path::new(&mine.folder).strip_prefix(place).ok()?;
        Path::new(&mine.source).ends_with(way).then(|| Path::new(&mine.source).ancestors().nth(way.components().count()).map(Path::to_path_buf))?
    };
    let tops: Vec<Option<PathBuf>> = work.repositories.iter().map(top).collect();
    let as_there = tops.first().cloned().flatten().filter(|first| tops.iter().all(|top| top.as_ref() == Some(first))).and_then(|top| Some(place.join(Path::new(&one.folder).strip_prefix(top).ok()?)));
    let inside = || work.repositories.iter().filter_map(|mine| Some(Path::new(&mine.folder).join(Path::new(&one.folder).strip_prefix(&mine.source).ok()?))).max();
    let empty = |path: &PathBuf| free(path) || std::fs::read_dir(path).is_ok_and(|mut names| names.next().is_none());
    let path = as_there.filter(|path| path != place).or_else(inside).filter(empty).or_else(|| numbered(place, name.to_owned()))?;
    Some((place.into(), path))
}

/// What `projects bases` tells of a project with several: its name, where
/// new work goes, the repository whose starting points it lists first, by
/// its id and folder, and at the end the way to each repository there and
/// what it starts from.
pub(super) struct Told {
    pub id: String,
    pub folder: String,
    pub name: String,
    pub destination: String,
    pub repositories: String,
}

pub(super) fn told(project: &Project) -> Result<Told, String> {
    let kept = repositories::now();
    let all = &project.all.repositories;
    let points = each(all, |one| Point::of(project.asked(one), From::Usual));
    // Where each stands in new work, whose agents start in the project's own
    // or above them all.
    let ways: Vec<String> = project.ways().iter().map(|way| way.to_string_lossy().into_owned()).collect();
    let start = project.own().and(ways.first()).map_or("", String::as_str);
    let mut first = None;
    let mut rows = Vec::new();
    for ((one, point), way) in all.iter().zip(&points).zip(&ways) {
        let ticked = project.ticked(one, &kept) && point.is_ok();
        if ticked {
            first.get_or_insert(one);
        }
        let starts = match point {
            Ok(point) => format!(r#""from":{},"here":{}"#, base(&point.usual()), base(&point.here)),
            Err(issue) => format!(r#""why":{}"#, quoted(cannot(&one.folder, *issue))),
        };
        let at = quoted(&repositories::way(start, way));
        rows.push(format!(r#"{{"id":{},"name":{},"at":{at},"ticked":{ticked},{starts}}}"#, quoted(&one.id), quoted(&one.name)));
    }
    let first = first.or(all.first()).ok_or(Issue::NotRepo.message())?;
    let id = project.row.repositories.iter().find(|mine| mine.source == first.source && mine.folder == project.asked(first)).map_or(&first.id, |mine| &mine.id);
    let root = project.all.root.as_str();
    let beside = if project.own().is_none() { loose::of(root).json() } else { String::new() };
    Ok(Told {
        id: id.clone(),
        folder: project.asked(first).to_owned(),
        name: Path::new(root).file_name().map_or_else(|| root.to_owned(), |name| name.to_string_lossy().into_owned()),
        destination: workspaces::destination(root).ok().and_then(|path| path.to_str().map(str::to_owned)).ok_or(Issue::NoAccess.message())?,
        repositories: format!(r#","repositories":[{}]{beside}"#, rows.join(",")),
    })
}

/// A starting point as `projects bases` tells it.
pub(super) fn base(base: &Base) -> String {
    let key = base.key.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!(r#"{{"key":"{key}","name":{},"detail":{},"short":{}}}"#, quoted(&base.name), quoted(&base.detail), quoted(&base.short))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laid(folders: &[&str]) -> Vec<String> {
        ways(above(folders).as_deref(), folders, Vec::new()).into_iter().map(|way| way.to_str().unwrap().to_owned()).collect()
    }

    #[test]
    fn repositories_stand_in_a_work_as_they_do_on_the_disk() {
        assert_eq!(laid(&["/w/acme/web", "/w/acme/server"]), ["web", "server"]);
        assert_eq!(laid(&["/w/acme/web", "/w/acme/libs/server"]), ["web", "libs/server"]);
        // None is ever the work's folder itself.
        assert_eq!(laid(&["/w/app", "/w/app/engine", "/w/site"]), ["app", "app/engine", "site"]);
        // Nothing but the disk itself has both: by their names, one inside
        // another in that one, two alike with a number.
        assert_eq!(laid(&["/a/Server", "/b/server", "/a/Server/tool"]), ["Server", "server-2", "Server/tool"]);
        // In a folder without Git one from elsewhere stands beside what is
        // there.
        let folders = ["/w/acme/api", "/x/api", "/x/docs"];
        let ways = ways(Some(Path::new("/w/acme")), &folders, vec!["api".into(), "docs".into()]);
        assert_eq!(ways, [Path::new("api"), Path::new("api-2"), Path::new("docs-2")]);
    }

    /// Where a branch is left behind that has to be seen: another name would
    /// be made beside it, and nobody told.
    #[test]
    fn another_name_is_tried_only_where_nothing_was_left() {
        let nowhere = Path::new("/nowhere/fix");
        for can_leave in [true, false] {
            let why = has("server", "ms/fix", can_leave);
            assert!(is_taken(&format!("{why} {}", making::after(nowhere, "ms/fix", &[]))), "{why}");
            assert!(!is_taken(&format!("{why} {}", making::after(nowhere, "ms/fix", &["web"]))), "{why}");
        }
        assert!(!is_taken("server: No space left on the disk. Nothing was made."));
    }

    #[test]
    fn an_outer_one_is_made_before_those_inside_it_and_others_at_once() {
        let sought = |path: &str| Sought { dir: "/".into(), path: path.into(), work: None, branch: String::new(), head: String::new(), base: None };
        let all = ["/p/app/engine/deep", "/p/web", "/p/app", "/p/app/engine", "/p/app-two"].map(sought);
        assert_eq!(waves(&all), [vec![1, 2, 4], vec![3], vec![0]]);
    }
}
