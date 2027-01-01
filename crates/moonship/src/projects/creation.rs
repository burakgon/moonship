//! CLI presentation of the same host-pinned workspace picker as the App.
use super::begin::first;
use super::together::{self, Project};
use crate::chat::js::J;
use crate::json::quoted;
use crate::review::workspaces::making::{self, Sought};
use crate::review::workspaces::{self, Answer, Call, Checkout, From, Issue, Key, Launch, Target, slug};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

pub(super) fn bases(mut core: UnixStream, id: &str) -> Result<String, String> {
    let folder = super::saved_place(&mut core, id)?;
    // A folder without Git has the repositories that stand in it by now.
    if super::checkout::describe(&folder).is_none() {
        super::repositories::look_in(&mut core, &folder);
    }
    // The starting points of a repository that is asked for by its own id
    // are that one's alone.
    let project = Project::of(&mut core, id)?;
    let several = project.several() && project.row.repositories.iter().all(|one| one.id != id || one.folder == project.row.start);
    let changed = uncommitted(if several { project.all.repositories.iter().map(|one| one.folder.clone()).collect() } else { vec![folder.clone()] });
    let told = if several { Some(together::told(&project)?) } else { None };
    let (id, folder) = told.as_ref().map_or((id, folder.as_str()), |told| (&told.id, &told.folder));
    let call = Call::saved(id, folder).with_default();
    let Answer::Project(mut project) = workspaces::run(core, false, call).map_err(|issue| issue.message())? else {
        return Err(super::UPDATE.into());
    };
    let several = told.map(|told| {
        (project.name, project.destination) = (told.name, told.destination);
        told.repositories
    });
    let bases = project.bases.iter().map(together::base).collect::<Vec<_>>().join(",");
    // Earlier clients reject unfamiliar names in the binary picker.
    // The Projects list can also offer Antigravity for interactive work.
    let agy = crate::directory::ANTIGRAVITY;
    let extra = crate::directory::program(agy).map(|_| agy);
    let agents = project.agents.iter().map(String::as_str).chain(extra).map(quoted).collect::<Vec<_>>().join(",");
    let changed = changed.recv_timeout(COUNTING).ok().flatten().map(|files| format!(r#","changed":{files}"#)).unwrap_or_default();
    Ok(format!(
        r#"{{"version":1,"name":{},"destination":{},"bases":[{bases}],"agents":[{agents}]{changed}{}}}"#,
        quoted(&project.name), quoted(&project.destination), several.unwrap_or_default(),
    ))
}

/// The longest the branches wait for how many files are not committed.
const COUNTING: Duration = Duration::from_secs(2);

/// How many files of a project's own folders are not committed: work that
/// goes in the folders themselves has them before it. Counted while the
/// branches are read, and not told where Git takes long over it.
fn uncommitted(folders: Vec<String>) -> mpsc::Receiver<Option<usize>> {
    let (tx, rx) = mpsc::channel();
    // One after another: the branches are read beside it.
    let count = move || folders.iter().filter_map(|folder| crate::review::uncommitted(std::path::Path::new(folder))).reduce(|all, one| all + one);
    let _ = std::thread::Builder::new().name("uncommitted".into()).spawn(move || tx.send(count()));
    rx
}

/// The newest commits of a saved project, for "Start from" on the New
/// workspace page (0.31): `{"version":1,"commits":[{"hash","subject",
/// "author","time"}]}`, newest first.
pub(super) fn commits(mut core: UnixStream, id: &str) -> Result<String, String> {
    let folder = super::saved_place(&mut core, id)?;
    let rows = workspaces::newest_commits(&folder, 30).map_err(|issue| issue.message())?;
    let rows: Vec<String> = rows
        .iter()
        .map(|(hash, subject, author, time)| format!(r#"{{"hash":"{hash}","subject":{},"author":{},"time":{time}}}"#, quoted(subject), quoted(author)))
        .collect();
    Ok(format!(r#"{{"version":1,"commits":[{}]}}"#, rows.join(",")))
}

/// The files of a saved project, one to a line, for a name after "@" on
/// the card: at the commit the branch of `key` stands for, or in its
/// folder as they are; and those of a folder that is in no list, by its path.
pub(super) fn files(mut core: UnixStream, id: &str, key: Option<&str>) -> Result<String, String> {
    const FILES: &str = "Use projects files ID [KEY], or projects files FOLDER.";
    let folder = match key {
        None if id.starts_with('/') => id.to_owned(),
        _ => super::saved_place(&mut core, id)?,
    };
    let commit = match key {
        None => None,
        Some(key) => {
            if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(FILES.into());
            }
            let mut bytes = [0; 32];
            for (i, byte) in bytes.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&key[i * 2..i * 2 + 2], 16).map_err(|_| FILES)?;
            }
            Some(workspaces::commit_of(&folder, bytes).map_err(|issue| issue.message())?)
        }
    };
    let paths = crate::review::files::listed(std::path::Path::new(&folder), commit.as_deref()).map_err(|issue| issue.short())?;
    // Half of what an answer may be: the first of a very large project.
    let mut text = String::new();
    for path in paths {
        if text.len() + path.len() + 1 > super::REPLY_LIMIT / 2 {
            break;
        }
        text += &path;
        text.push('\n');
    }
    Ok(text)
}

const CREATE: &str = "Use projects create ID NAME [--base KEY | --latest KEY | --commit HASH] [--branch BRANCH] [--repositories ID,ID] [--from ID KEY|HASH]... [--agent PROGRAM [--model MODEL [--effort LEVEL]]] [--task TEXT] [--with KEY] [--watch KEY].";
const SHARE: &str = "Use projects share ID NAME [--agent PROGRAM [--model MODEL [--effort LEVEL]]] [--task TEXT].";
const TEMP: &str = "Use projects temp [FOLDER] [--agent PROGRAM [--model MODEL [--effort LEVEL]]] [--task TEXT].";

#[derive(Default)]
pub(super) struct Options<'a> {
    /// The branch it starts from, by the key `projects bases` tells, and
    /// whether at its newest: of several repositories the first one's.
    pub base: Option<Key>,
    pub latest: bool,
    pub agent: &'a str,
    pub task: Option<&'a str>,
    pub choice: crate::models::Choice,
    /// The branch's whole name, and a commit to start from (0.31).
    pub branch: Option<&'a str>,
    pub commit: Option<&'a str>,
    /// The repositories that get the branch, by their ids: else the ones
    /// that are ticked.
    pub repositories: Option<Vec<&'a str>>,
    /// What each of these starts from, by its id: a branch at its newest, or
    /// a commit.
    pub from: Vec<(&'a str, From<'a>)>,
    /// What it starts from, where that has a name the list does not know.
    pub called: Option<first::From>,
    /// For a conversation that goes there later ([`alone`]).
    pub alone: bool,
    /// What it is one of several for ([`super::abreast`]).
    pub with: Option<&'a str>,
    /// By what whoever waits for it asks how far it is ([`super::progress`]).
    pub watch: Option<&'a str>,
}

/// A starting point's key, as `projects bases` tells it.
fn key(text: &str) -> Result<Key, String> {
    const CHOOSE: &str = "Choose a starting point from projects bases.";
    if text.len() != 64 || !text.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(CHOOSE.into());
    }
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).map_err(|_| CHOOSE)?;
    }
    Ok(bytes)
}

/// What the words after a name say, those of `usage`.
fn options<'a>(args: &[&'a str], usage: &str) -> Result<Options<'a>, String> {
    let create = usage == CREATE;
    let mut result = Options::default();
    let mut rest = args;
    while let [flag, value, after @ ..] = rest {
        let (flag, value) = (*flag, *value);
        rest = after;
        // No model is something to say: the agent's own choice this time.
        if value.is_empty() && flag != "--model" {
            return Err(usage.into());
        }
        match flag {
            "--base" | "--latest" if create && result.base.is_none() && result.commit.is_none() => {
                result.base = Some(key(value)?);
                result.latest = flag == "--latest";
            }
            "--repositories" if create && result.repositories.is_none() => result.repositories = Some(value.split(',').collect()),
            "--from" if create && let [of, after @ ..] = rest && result.from.iter().all(|(id, _)| *id != value) => {
                rest = after;
                let commit = (4..=40).contains(&of.len()) && of.bytes().all(|c| c.is_ascii_hexdigit());
                result.from.push((value, if commit { From::Commit(of) } else { From::Key(key(of)?) }));
            }
            "--branch" if create && result.branch.is_none() => {
                crate::projects::settings::branch_name_ok(value)?;
                result.branch = Some(value);
            }
            "--commit" if create && result.commit.is_none() && result.base.is_none() => result.commit = Some(value),
            "--with" if create && result.with.is_none() && super::abreast::key_ok(value) => result.with = Some(value),
            "--watch" if create && result.watch.is_none() && super::abreast::key_ok(value) => result.watch = Some(value),
            "--agent" if result.agent.is_empty() => result.agent = value,
            "--task" if result.task.is_none() => result.task = Some(value),
            "--model" if result.choice.model.is_empty() && !result.choice.none => {
                result.choice.none = value.is_empty();
                result.choice.model = value.into();
            }
            "--effort" if result.choice.effort.is_empty() => result.choice.effort = value.into(),
            // A chat's mode at its start, as a scheduled run gives it.
            "--mode" if result.choice.mode.is_empty() && crate::models::mode_told(value) => result.choice.mode = value.into(),
            _ => return Err(usage.into()),
        }
    }
    if !rest.is_empty() {
        return Err(usage.into());
    }
    // A model of the agent's list, told at its start: never a flag, and
    // never to a shell.
    let chose = crate::models::Choice { mode: String::new(), ..result.choice.clone() } != crate::models::Choice::default();
    if !result.choice.mode.is_empty() && !result.agent.starts_with("chat:") {
        return Err(usage.into());
    }
    let told = if result.choice.none { result.choice.effort.is_empty() } else { crate::models::told(&result.choice.model, &result.choice.effort) };
    if chose && (result.agent.is_empty() || !told) {
        return Err(usage.into());
    }
    // A chat not offered here is refused in plain words, before anything
    // is made.
    if let Some(chat) = crate::chat::named(result.agent).filter(|chat| !crate::chat::agents().contains(chat)) {
        return Err(crate::chat::refused(chat));
    }
    if result.agent.starts_with("chat:") && crate::chat::named(result.agent).is_none() && crate::review::workspaces::profile_word(result.agent).is_none() {
        return Err(format!("{} names no agent that can be a chat.", result.agent));
    }
    if result.task.is_some_and(|text| !workspaces::valid_task(result.agent, text)) {
        return Err("Choose an interactive agent and enter a task of up to 16 KB.".into());
    }
    result.task.map_or(Ok(()), crate::chat::secrets::start::stand)?;
    Ok(result)
}

/// The agent that `args` of `create`, or of `share`, start, with its first
/// words and what was chosen for it: once it is known that it can start here.
pub(super) fn agent_of<'a>(args: &[&'a str], create: bool) -> Result<(&'a str, Option<&'a str>, crate::models::Choice), String> {
    let Options { agent, task, choice, .. } = options(args, if create { CREATE } else { SHARE })?;
    workspaces::program(agent, task, &choice).map_err(|issue| issue.message())?;
    Ok((agent, task, choice))
}

/// Whether what `args` start can start on this computer: asked before
/// anything is made for it.
pub(super) fn checked(args: &[&str]) -> Result<(), String> {
    agent_of(args, false).map(drop)
}

pub(super) fn create(core: UnixStream, id: &str, title: &str, args: &[&str]) -> Result<String, String> {
    create_from(core, id, title, args, None)
}

/// The same from what goes by another name than its options say: a pull
/// request, which they know by its commit.
pub(super) fn create_from(core: UnixStream, id: &str, title: &str, args: &[&str], called: Option<first::From>) -> Result<String, String> {
    let options = Options { called, ..options(args, CREATE)? };
    super::progress::watched(options.watch, || created(core, id, title, options))
}

/// A new branch of project `id` from its usual one, in a folder of its own,
/// for a conversation that is named by `words` and goes there once its agent
/// can: with all that a new piece of work has, and nothing in it that runs. It
/// is in no list yet: what the Core is told of it once the conversation is
/// there, with the `trees` that were made, for [`unmake`].
pub(super) fn alone(core: UnixStream, id: &str, words: &str) -> Result<J, String> {
    let made = created(core, id, "", Options { task: Some(words), alone: true, ..Options::default() })?;
    J::parse(&made).ok_or_else(|| super::CHECK.into())
}

/// What [`alone`] tells of a new branch.
pub(super) fn made_alone(source: &str, title: &str, folder: &str, trees: &[Sought], warning: &str) -> J {
    let tree = |it: &Sought| {
        let path = |path: &Path| path.to_string_lossy().into_owned();
        J::obj().with("dir", path(&it.dir)).with("path", path(&it.path)).with("branch", it.branch.as_str()).with("head", it.head.as_str())
    };
    let told = J::obj().with("source", source).with("title", title).with("folder", folder).with("trees", J::Arr(trees.iter().map(tree).collect()));
    if warning.is_empty() { told } else { told.with("warning", warning) }
}

/// The same for one that comes from another computer with its code: at
/// `commit`, on `branch` where that is said, called by `words`.
pub(super) fn arrived(core: UnixStream, id: &str, words: &str, branch: Option<&str>, commit: &str) -> Result<J, String> {
    let made = created(core, id, "", Options { task: Some(words), branch, commit: Some(commit), alone: true, ..Options::default() })?;
    J::parse(&made).ok_or_else(|| super::CHECK.into())
}

/// The worktrees that `made` tells of, as [`made_alone`] does.
fn trees_of(made: &J) -> Vec<Sought> {
    let place = made.str("place").map(PathBuf::from);
    let trees = made.arr("trees").iter().filter_map(|tree| {
        let path = |key: &str| tree.str(key).filter(|path| path.starts_with('/')).map(PathBuf::from);
        Some(Sought { dir: path("dir")?, path: path("path")?, work: place.clone(), branch: tree.str("branch")?.to_owned(), head: tree.str("head")?.to_owned(), base: None })
    });
    trees.collect()
}

/// Takes one away that [`arrived`] made and that nobody went to, with all that
/// was laid in it: it is where it came from.
pub(super) fn take_away(made: &J) {
    for tree in trees_of(made) {
        making::unmake(&tree);
    }
}

/// Takes a branch away that [`alone`] made and nobody went to, with its
/// folder: one in which something is by now stays.
pub(super) fn unmake(made: &J) {
    let place = made.str("place").map(PathBuf::from);
    let as_made = |it: &Sought| super::tools::git(&it.path, &["status", "--porcelain"], std::time::Duration::from_secs(20)).is_some_and(|said| said.trim().is_empty());
    let mut stays = false;
    // One that lies inside another goes before that one.
    let mut trees = trees_of(made);
    trees.sort_by_key(|it| std::cmp::Reverse(it.path.components().count()));
    for tree in trees {
        if as_made(&tree) {
            making::unmake(&tree);
        } else {
            stays |= tree.path.exists();
        }
    }
    if let Some(place) = place.filter(|_| !stays) {
        let _ = std::fs::remove_dir_all(place);
    }
}

fn created(mut core: UnixStream, id: &str, title: &str, mut options: Options<'_>) -> Result<String, String> {
    if (title.is_empty() && options.task.is_none()) || !super::valid_label(title, 512) {
        return Err(Issue::Invalid.message().into());
    }
    let project = Project::of(&mut core, id)?;
    if project.several() {
        return together::create(core, title, id, &options, &project);
    }
    // The one it has is named as any other.
    for one in options.repositories.iter().flatten().chain(options.from.iter().map(|(id, _)| id)) {
        project.find(one)?;
    }
    match options.from.first() {
        Some((_, From::Key(key))) if options.base.is_none() && options.commit.is_none() => (options.base, options.latest) = (Some(*key), true),
        Some((_, From::Commit(hash))) if options.base.is_none() && options.commit.is_none() => options.commit = Some(hash),
        _ => {}
    }
    let folder = super::saved_place(&mut core, id)?;
    // Git would take the repository around it, as of a home, for its own.
    if super::checkout::describe(&folder).is_none() {
        return Err(Issue::NotRepo.message().into());
    }
    // Copies that would outlast the wait are refused before anything is
    // made: a workspace never goes on being made after a refusal.
    super::bring::ready(std::path::Path::new(&folder))?;
    // A commit that is not there is said in words before anything is made.
    if let Some(why) = options.commit.and_then(|hash| workspaces::commit_refused(&folder, hash)) {
        return Err(why);
    }
    let call = Call::saved(id, &folder);
    // None said: the project's usual branch, as every new work starts from
    // it, never what happens to be checked out.
    let usual = || -> Result<Key, &'static str> {
        let stream = core.try_clone().map_err(|_| super::UPDATE)?;
        let Answer::Project(project) = workspaces::run(stream, false, call.clone().with_default()).map_err(|e| e.message())? else {
            return Err(super::UPDATE);
        };
        project.usual().map(|base| base.key).ok_or(Issue::NoHistory.message())
    };
    let mut base = options.base.map_or_else(usual, Ok)?;
    // And that at its newest: a branch on the server is asked for it. A
    // commit that was said is that commit.
    let latest = options.latest || options.base.is_none() && options.commit.is_none();
    // How often that is looked for again.
    let mut looks = 3;
    for title in super::names::choices(title, options.task) {
        let (made, creation) = loop {
            let launch = Launch { target: Target::New { base, name: slug(&title) }, agent: options.agent.into() };
            let stream = core.try_clone().map_err(|_| super::UPDATE)?;
            // Only a known collision before Git starts may try another name.
            let mut creation = workspaces::Creation { task: options.task.filter(|_| !options.alone), alone: options.alone, choice: options.choice.clone(), latest, copies_checked: true, branch: options.branch.map(str::to_owned), commit: options.commit.map(str::to_owned), called: options.called.clone(), with: options.with.map(str::to_owned), ..Default::default() };
            let made = workspaces::start(stream, call.clone().named(&title).launch(launch), &mut creation);
            // It moved since, as where another start has just had its server
            // asked: nothing was made yet.
            if matches!(made, Err(Issue::Changed)) && creation.status.is_empty() && options.base.is_none() && options.commit.is_none() && looks > 0 {
                looks -= 1;
                base = usual()?;
                continue;
            }
            break (made, creation);
        };
        match made {
            Err(Issue::Conflict) => continue,
            Err(_) if !creation.why.is_empty() => return Err(creation.why),
            Err(e) => return Err(e.message().into()),
            Ok(answer @ (Answer::Opened(_) | Answer::Created(_))) => {
                let warning = if creation.incomplete {
                    "Some ignored files could not be copied. Check .worktreeinclude.".to_owned()
                } else if !creation.unbrought.is_empty() {
                    format!("{} Check the project’s settings.", creation.unbrought.join(" "))
                } else { creation.unnoted };
                let terminal = match answer {
                    Answer::Opened(terminal) => terminal,
                    Answer::Created(made) if options.alone => {
                        let branch = super::checkout::describe(&made.path).map(|(_, branch)| branch).unwrap_or_default();
                        let tree = Sought { dir: folder.into(), path: made.path.clone().into(), work: None, branch, head: made.head.clone(), base: None };
                        return Ok(made_alone(id, &title, &made.path, &[tree], &warning).text());
                    }
                    _ => return Err("Workspace saved. Open it from Projects to retry the terminal.".into()),
                };
                let warning = if warning.is_empty() { warning } else { format!(r#","warning":{}"#, quoted(&warning)) };
                return Ok(format!(
                    r#"{{"version":1,"terminal":{terminal},"name":{},"head":"{}","baseStatus":"{}"{warning}}}"#,
                    quoted(&title), creation.head, creation.status,
                ));
            }
            _ => return Err(super::CHECK.into()),
        }
    }
    Err(Issue::Conflict.message().into())
}

/// One more repository for a piece of work that is there.
pub(super) fn join(core: UnixStream, row: &str, id: &str, options: &[&str]) -> Result<String, String> {
    match options {
        [] => together::join(core, row, id, None),
        ["--from", from] => together::join(core, row, id, Some(key(from)?)),
        _ => Err("Use projects join ID REPOSITORY [--from KEY].".into()),
    }
}

/// New work an earlier window or phone asks for by the binary picker, which
/// knows of one repository: where the project of row `id` has several, it is
/// made in each that is ticked. None where it has one, which the picker
/// makes itself.
pub(crate) fn in_each(core: &mut UnixStream, id: &str, title: &str, base: Key, agent: &str) -> Option<Result<u32, Issue>> {
    let project = Project::of(core, id).ok().filter(Project::several)?;
    let options = Options { base: Some(base), agent, ..Options::default() };
    let Ok(stream) = core.try_clone() else { return Some(Err(Issue::Offline)) };
    // Its answer holds no words, only what kind of trouble it is.
    let made = together::create(stream, title, id, &options, &project).map_err(|why| if why.contains(" already") { Issue::Conflict } else { Issue::Check });
    Some(made.and_then(|made| crate::chat::js::J::parse(&made).and_then(|made| made.num("terminal")).map(|terminal| terminal as u32).ok_or(Issue::Check)))
}

/// The computer that has the folder finds the agent, as for a checkout.
pub(super) fn share(mut core: UnixStream, id: &str, title: &str, options: &[&str]) -> Result<String, String> {
    begin(&mut core, &["share", id, title], &self::options(options, SHARE)?)
}

/// One more Terminal of the row `id` itself, begun with an agent, or a shell.
pub(super) fn tab(mut core: UnixStream, id: &str, options: &[&str]) -> Result<String, String> {
    begin(&mut core, &["begin-tab", id], &self::options(options, SHARE)?)
}

/// Work without a project in `folder`, begun with an agent, or a shell.
pub(super) fn temp(mut core: UnixStream, folder: &str, options: &[&str]) -> Result<String, String> {
    let options = self::options(options, TEMP)?;
    if let Some(at) = super::places::named(folder).ok().as_deref().and_then(Path::to_str) {
        first::says(&mut core, options.agent, &first::at(at));
    }
    begin(&mut core, &["temp", folder], &options)
}

/// Asks the Core to begin `what` with the agent the options say, which is
/// looked for here.
fn begin(core: &mut UnixStream, what: &[&str], Options { agent, task, choice, .. }: &Options<'_>) -> Result<String, String> {
    let (argv, _) = workspaces::program(agent, *task, choice).map_err(Issue::message)?;
    let executable = if agent.is_empty() { "" } else { &argv[0] };
    let first = First { agent, executable, task: *task, choice };
    super::exchange(core, false, &[what, &[agent, executable], &first.told()].concat())
}

/// Only the worker and its Core see the resolved executable. The first
/// message travels with the launch and is never part of the saved card.
pub(crate) struct First<'a> {
    pub agent: &'a str,
    pub executable: &'a str,
    pub task: Option<&'a str>,
    pub choice: &'a crate::models::Choice,
}

impl First<'_> {
    /// What follows the title for the Core: the first words, and the
    /// model and effort after them, an empty word where there are none.
    /// A worker before 0.19 sent the words alone. No model said on purpose
    /// is an empty model after the words, which a Core before 0.25 takes
    /// for none said.
    /// A mode, which only a run of a scheduled task gives, goes fourth: no
    /// model there is the profile's own.
    pub fn told(&self) -> Vec<&str> {
        if !self.choice.mode.is_empty() {
            return vec![self.task.unwrap_or(""), &self.choice.model, &self.choice.effort, &self.choice.mode];
        }
        if self.choice.model.is_empty() && !self.choice.none {
            return self.task.into_iter().collect();
        }
        vec![self.task.unwrap_or(""), &self.choice.model, &self.choice.effort]
    }
}

/// The first words and the choice after a title, as [`First::told`] puts
/// them.
pub(crate) fn first_after<'a>(after: &[&'a str]) -> Option<(Option<&'a str>, crate::models::Choice)> {
    match after {
        [] => Some((None, Default::default())),
        [task] => Some((Some(task), Default::default())),
        [task, model, effort] => Some(((!task.is_empty()).then_some(*task), crate::models::Choice { model: (*model).into(), effort: (*effort).into(), none: model.is_empty(), ..Default::default() })),
        [task, model, effort, mode] if crate::models::mode_told(mode) => Some(((!task.is_empty()).then_some(*task), crate::models::Choice { model: (*model).into(), effort: (*effort).into(), none: false, mode: (*mode).into() })),
        _ => None,
    }
}

/// A Core from before 0.17 reads a link after the folder, here and
/// below. That position stays empty.
pub(crate) fn creation_slot(
    core: &mut UnixStream, source: &str, folder: &str, title: &str, first: &First<'_>,
) -> Result<(), Issue> {
    let mut args = vec!["creation-slot", source, folder, "", title];
    if first.task.is_some() {
        args.extend([first.agent, first.executable]);
    }
    match super::exchange(core, false, &args).as_deref() {
        Ok("ready") => Ok(()),
        Ok("used") => Err(Issue::Conflict),
        Err(reason) if reason == super::catalog::FULL => Err(Issue::Capacity),
        Err(reason) if reason == Issue::Unavailable.message() => Err(Issue::Unavailable),
        _ => Err(Issue::Changed),
    }
}

/// Only this computer's worker sends this Core request, after checking
/// Git's newly created checkout. With the trouble goes why the list did not
/// take it, where nothing of it is in there for sure.
pub(crate) fn open_created(
    core: &mut UnixStream,
    source: &str,
    created: Checkout,
    first: &First<'_>,
    title: &str,
) -> Result<Answer, (Issue, Option<String>)> {
    use super::catalog::{ANOTHER, FULL, STORAGE, UNREADABLE, UNREAD_AGAIN};
    let mut args = vec!["open-created", source, &created.path, "", first.agent, first.executable, title];
    args.extend(first.told());
    let result = super::exchange(core, false, &args).map_err(|why| {
        let issue = if why == super::CHECK { Issue::Check } else { Issue::Save };
        (issue, Some(why).filter(|why| [ANOTHER, FULL, STORAGE, UNREADABLE, UNREAD_AGAIN].contains(&why.as_str())))
    })?;
    match result.parse().map_err(|_| (Issue::Check, None))? {
        0 => Ok(Answer::Created(created)),
        id => Ok(Answer::Opened(id)),
    }
}

#[test]
fn an_older_core_supporting_shared_folders_does_not_advertise_first_messages() {
    use crate::wire::{self, Reply, Request, Writer};
    let (worker, mut core) = UnixStream::pair().unwrap();
    let old = std::thread::spawn(move || {
        for prefix in ["with-temps", "with-tasks", "with-titles"] {
            let input = wire::receive(&mut core, super::REQUEST_LIMIT).unwrap();
            let Some(Request::Projects(call)) = Request::decode(&input) else { panic!() };
            assert_eq!(call.0, [prefix, "list"]);
            let reply = if prefix != "with-titles" {
                Reply::Failed { reason: super::UNKNOWN.into() }.encode()
            } else {
                // Version 0.16 ProjectSnapshot with names and no rows.
                Writer::default().tag(25).u32(0).str("").u32(1).finish()
            };
            wire::send(&mut core, &reply).unwrap();
        }
    });
    let text = super::run(worker, false, &["list"]).unwrap();
    old.join().unwrap();
    assert!(text.contains(r#""sharedWorkspaces":true"#));
    assert!(!text.contains("workspaceTasks") && !text.contains("taskAgents"));
}

#[test]
fn a_new_workspace_tells_its_core_the_first_words_then_the_model_and_effort_and_nothing_more() {
    use crate::models::Choice;
    let said = Choice { model: "fable".into(), effort: "high".into(), none: false, ..Default::default() };
    let none = Choice { none: true, ..Default::default() };
    for task in [None, Some("Fix it")] {
        let told = |choice: &Choice| First { agent: "agent:claude", executable: "agent:claude", task, choice }.told().into_iter().map(str::to_owned).collect::<Vec<_>>();
        // The words alone, else three: as a Core of 0.26 reads them.
        assert_eq!(told(&Choice::default()), task.into_iter().map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(told(&said), [task.unwrap_or(""), "fable", "high"]);
        assert_eq!(told(&none), [task.unwrap_or(""), "", ""]);
        // A run's mode, fourth: a Core of 0.29 starts its chat in it.
        let run = Choice { mode: "acceptEdits".into(), ..said.clone() };
        assert_eq!(told(&run), [task.unwrap_or(""), "fable", "high", "acceptEdits"]);
        for choice in [Choice::default(), said.clone(), none.clone(), run.clone()] {
            let words = told(&choice);
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            assert_eq!(first_after(&words), Some((task, choice)), "{words:?}");
        }
    }
    // A fourth word is no new workspace's.
    assert_eq!(first_after(&["Fix it", "fable", "high", "--verbose"]), None);
}
