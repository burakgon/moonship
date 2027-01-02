//! One worktree operation per stream. The server resolves the terminal
//! on the original Core connection. A lost reply is never replayed.
use super::*;
use crate::sys::Waits as _;
use crate::wire::{self, Reader, Reply, Request, Writer};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    terminal: u32,
    folder: Key,
    saved: Option<Saved>,
    launch: Option<Launch>,
    browse: Option<Browse>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Saved {
    id: String,
    title: String,
    /// Whether to tell where a separate task starts.
    main: bool,
}

impl Call {
    pub fn list(terminal: u32, folder: &str) -> Self {
        Self {
            terminal,
            folder: sys::sha256(folder.as_bytes()),
            saved: None,
            launch: None,
            browse: None,
        }
    }
    pub fn saved(id: &str, folder: &str) -> Self {
        Self {
            saved: Some(Saved { id: id.into(), title: String::new(), main: false }),
            ..Self::list(0, folder)
        }
    }
    /// Ask for [`DEFAULT`] on one of the bases. Only a computer that keeps
    /// the names of workspaces understands it.
    pub fn with_default(mut self) -> Self {
        if let Some(source) = &mut self.saved {
            source.main = true;
        }
        self
    }
    pub fn browse(mut self, browse: Browse) -> Self {
        self.browse = Some(browse);
        self.launch = None;
        self
    }
    pub fn named(mut self, title: &str) -> Self {
        if let Some(source) = &mut self.saved {
            source.title = title.trim().to_owned();
        }
        self
    }
    fn mutating(&self) -> bool {
        self.launch.is_some() || self.browse.as_ref().is_some_and(|b| b.open.is_some())
    }
    pub fn launch(mut self, start: Launch) -> Self {
        self.browse = None;
        self.launch = Some(start);
        self
    }
    pub fn write(&self, w: &mut Writer) {
        w.u32(self.terminal).bytes(&self.folder);
        if let Some(source) = &self.saved {
            let named = !source.title.is_empty();
            let kind = if named { 5 } else if source.main && self.launch.is_none() { 6 } else { 4 };
            // Up to 0.16 a link to a GitHub issue stood after the id.
            w.u32(kind).str(&source.id).str("");
            if named {
                w.str(&source.title);
            }
        }
        if let Some(browse) = &self.browse {
            w.u32(3);
            browse.write(w);
        } else if let Some(request) = &self.launch {
            match &request.target {
                Target::Existing(key) => {
                    w.u32(1).bytes(key);
                }
                Target::New { base, name } => {
                    w.u32(2).bytes(base).str(name);
                }
            }
            w.str(&request.agent);
        } else {
            w.u32(0);
        }
    }
    pub fn read(r: &mut Reader) -> Option<Self> {
        let terminal = r.u32()?;
        let folder = r.bytes()?.try_into().ok()?;
        let mut number = r.u32()?;
        let saved = if let 4..=6 = number {
            let main = number == 6;
            let (id, _link) = (r.str()?, r.str()?);
            let title = if number == 5 { r.str()? } else { String::new() };
            number = r.u32()?;
            if terminal != 0 || !crate::projects::valid_id(&id) || number > 2 || main && number != 0 {
                return None;
            }
            Some(Saved { id, title, main })
        } else {
            None
        };
        if number == 3 {
            return Some(Self {
                terminal,
                folder,
                saved: None,
                launch: None,
                browse: Some(Browse::read(r)?),
            });
        }
        let launch = if number == 0 {
            None
        } else {
            let key = r.bytes()?.try_into().ok()?;
            let target = match number {
                1 => Target::Existing(key),
                2 => {
                    let name = r.str()?;
                    if name.is_empty() || name.len() > 64 || slug(&name) != name {
                        return None;
                    }
                    Target::New { base: key, name }
                }
                _ => return None,
            };
            let agent = r.str()?;
            if !agent.is_empty() && agents::Agent::named(&agent).is_none() {
                return None;
            }
            Some(Launch { target, agent })
        };
        let call = Self { terminal, folder, saved, launch, browse: None };
        call.valid_name().then_some(call)
    }

    fn valid_name(&self) -> bool {
        let Some(source) = &self.saved else { return true };
        source.title.is_empty()
            || crate::projects::valid_title(&source.title)
                && matches!(self.launch.as_ref().map(|plan| &plan.target),
                    Some(Target::New { name, .. }) if slug(&source.title) == *name)
    }
}

fn row(w: &mut Writer, c: &Checkout) {
    let flags = (c.main as u32)
        | (c.current as u32) << 1
        | (c.missing as u32) << 2
        | (c.locked as u32) << 3;
    w.bytes(&c.key)
        .str(&c.path)
        .str(&c.branch)
        .str(&c.head)
        .u32(flags);
}
fn read_row(r: &mut Reader) -> Option<Checkout> {
    let key = r.bytes()?.try_into().ok()?;
    let path = r.str()?;
    let branch = r.str()?;
    let head = r.str()?;
    let flags = r.u32()?;
    if flags > 15
        || !Path::new(&path).is_absolute()
        || path.contains('\0')
        || path.len() > 4096
        || branch.len() > 4096
        || (!head.is_empty() && !history::oid(&head))
    {
        return None;
    }
    Some(Checkout {
        key,
        path,
        branch,
        head,
        main: flags & 1 != 0,
        current: flags & 2 != 0,
        missing: flags & 4 != 0,
        locked: flags & 8 != 0,
    })
}

fn encode(answer: Result<Answer>) -> Vec<u8> {
    let mut w = Writer::default();
    match answer {
        Err(e) => {
            w.tag(0).u32(e as u32);
        }
        Ok(Answer::Folders(rows)) => {
            w.tag(4);
            rows.write(&mut w);
        }
        Ok(Answer::Project(p)) => {
            w.tag(1)
                .str(&p.name)
                .str(&p.destination)
                .u32(p.checkouts.len() as u32);
            for c in &p.checkouts {
                row(&mut w, c)
            }
            w.u32(p.bases.len() as u32);
            for b in &p.bases {
                w.bytes(&b.key).str(&b.name).str(&b.detail).str(&b.short);
            }
            w.strs(&p.agents);
        }
        Ok(Answer::Opened(id)) => {
            w.tag(2).u32(id);
        }
        Ok(Answer::Created(c)) => {
            w.tag(3);
            row(&mut w, &c)
        }
    }
    w.finish()
}

fn decode(bytes: &[u8], call: &Call) -> Option<Result<Answer>> {
    let mut r = Reader(bytes);
    let reply = match r.u8()? {
        0 => {
            use Issue::*;
            let issues = [
                NotRepo,
                NoAccess,
                Changed,
                Missing,
                NoHistory,
                Conflict,
                Invalid,
                Unavailable,
                Launch,
                Check,
                Busy,
                Old,
                Offline,
                TooMany,
                InProject,
                Broken,
                Access,
                Save,
                Capacity,
                Settings,
            ];
            let n = r.u32()?;
            Err(issues.into_iter().find(|i| *i as u32 == n)?)
        }
        4 if call.browse.is_some() && !call.mutating() => {
            Ok(Answer::Folders(Folders::read(&mut r)?))
        }
        1 if call.launch.is_none() && call.browse.is_none() => {
            let name = r.str()?;
            let destination = r.str()?;
            let n = r.u32()?;
            if n > 512
                || name.len() > 4096
                || destination.len() > 8192
                || !destination.starts_with('/')
                || destination.contains('\0')
            {
                return None;
            }
            let mut seen = std::collections::HashSet::new();
            let mut checkouts = vec![];
            for _ in 0..n {
                let entry = read_row(&mut r)?;
                if !seen.insert(entry.key) {
                    return None;
                }
                checkouts.push(entry);
            }
            if checkouts.iter().filter(|c| c.current).count() != 1 {
                return None;
            }
            let n = r.u32()?;
            if n > 201 {
                return None;
            }
            let mut bases = vec![];
            for _ in 0..n {
                let key = r.bytes()?.try_into().ok()?;
                let name = r.str()?;
                let detail = r.str()?;
                let short = r.str()?;
                if !seen.insert(key)
                    || name.len() > 4096
                    || detail.len() > 96
                    || short.len() != 9
                    || !short.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return None;
                }
                bases.push(Base {
                    key,
                    name,
                    detail,
                    short,
                })
            }
            let agents = r.strs()?;
            if agents.len() > agents::AGENTS.len()
                || agents.iter().any(|a| agents::Agent::named(a).is_none())
            {
                return None;
            }
            Ok(Answer::Project(Project {
                name,
                destination,
                checkouts,
                bases,
                agents,
            }))
        }
        2 if call.mutating() => {
            let id = r.u32()?;
            if id == 0 {
                return None;
            }
            Ok(Answer::Opened(id))
        }
        3 if matches!(
            call.launch,
            Some(Launch {
                target: Target::New { .. },
                ..
            })
        ) =>
        {
            Ok(Answer::Created(read_row(&mut r)?))
        }
        _ => return None,
    };
    r.end(reply)
}

fn launch(core: &mut UnixStream, cwd: &str, argv: Vec<String>, env: Vec<String>) -> Result<u32> {
    let request = Request::Open {
        argv,
        cwd: cwd.into(),
        env,
    };
    // A Bridge's channel comes non-blocking: a folder browsed from home
    // asked nothing on it before.
    core.set_nonblocking(false).map_err(|_| Issue::Offline)?;
    core.reads_within(Some(Duration::from_secs(5)))
        .map_err(|_| Issue::Offline)?;
    wire::send(core, &request.encode()).map_err(|_| Issue::Check)?;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        let bytes = wire::receive(core, 8 << 20).map_err(|_| Issue::Check)?;
        match Reply::decode(&bytes) {
            Some(Reply::Sidebar(_) | Reply::Facts(_)) => {}
            Some(Reply::Opened { id }) => return Ok(id),
            Some(Reply::Failed { .. }) => return Err(Issue::Launch),
            _ => return Err(Issue::Check),
        }
    }
    Err(Issue::Check)
}

/// Projects can report details of a new checkout. The older binary
/// picker continues to return its original Answer.
#[derive(Default)]
pub(crate) struct Creation<'a> {
    pub task: Option<&'a str>,
    /// The model and effort the agent is told.
    pub choice: crate::models::Choice,
    pub latest: bool,
    pub head: String,
    pub status: &'static str,
    pub incomplete: bool,
    /// The folders of the project that did not come along, by name.
    pub unbrought: Vec<String>,
    /// Whether the copies it brings along were checked already, with
    /// words the asker is told.
    pub copies_checked: bool,
    /// The branch's whole name as a person wrote it, in place of the one
    /// the project's pattern makes of the name (0.31).
    pub branch: Option<String>,
    /// A commit to start from by its hash, in place of a branch's (0.31).
    pub commit: Option<String>,
    /// What it starts from as a person calls it: none said, it is the name
    /// of the branch, or the commit's.
    pub called: Option<crate::projects::begin::first::From>,
    /// Why nothing was made, in words, where Git says one.
    pub why: String,
    /// It is made for a conversation that is there and goes to it once it
    /// can: nothing opens in it, and the Core hears of it then.
    pub alone: bool,
    /// What it is one of several for, by a name of their own; and why that
    /// could not be kept, in a sentence.
    pub with: Option<String>,
    pub unnoted: String,
}

pub(crate) fn start(mut core: UnixStream, call: Call, creation: &mut Creation<'_>) -> Result<Answer> {
    let task = creation.task;
    if !call.valid_name() {
        return Err(Issue::Invalid);
    }
    static ACTIVE: AtomicUsize = AtomicUsize::new(0);
    struct Permit;
    impl Drop for Permit {
        fn drop(&mut self) {
            ACTIVE.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let jobs = ACTIVE.fetch_add(1, Ordering::Relaxed);
    let _guard = Permit;
    // As many as are given one task at once, and as many again for the
    // pages that read a project's branches meanwhile.
    if jobs >= 2 * crate::projects::abreast::MOST {
        return Err(Issue::Busy);
    }
    // Resolve a saved ID on this Core. Its directory outlives any shell,
    // and a live shell can cd without changing its workspace.
    let folder = if let Some(source) = &call.saved {
        let folder = crate::projects::saved_place(&mut core, &source.id).map_err(|_| Issue::Missing)?;
        if sys::sha256(folder.as_bytes()) != call.folder || call.browse.is_some() {
            return Err(Issue::Changed);
        }
        folder
    } else if call.terminal == 0 && call.folder == sys::sha256(b"")
        && call.browse.as_ref().is_some_and(|browse| !browse.here)
    {
        String::new()
    } else {
        super::super::transport::terminal_folder(&mut core, call.terminal, call.folder)
            .map_err(|_| Issue::Changed)?
    };
    let home = home().ok_or(Issue::NoAccess)?;
    if let Some(browse) = &call.browse {
        let result = browse.resolve(&home, &folder)?;
        if browse.open.is_some() {
            let (argv, _, mut env) = cli::local_shell(&settings::current());
            env.retain(|s| !s.starts_with("SSH_"));
            return launch(&mut core, &result.path, argv, env).map(Answer::Opened);
        }
        return Ok(Answer::Folders(result));
    }
    let root = repository(Path::new(&folder)).map_err(super::not_repo)?;
    if call.saved.is_some() && root != folder {
        return Err(Issue::Changed);
    }
    let mut project = describe(&root, &home)?;
    let Some(plan) = call.launch else {
        if call.saved.is_some_and(|saved| saved.main) {
            let main = project.checkouts.iter().find(|c| c.main).map_or_else(|| root.clone(), |c| c.path.clone());
            mark_default(&root, &main, &mut project.bases);
        }
        return Ok(Answer::Project(project));
    };
    let (argv, env) = program(&plan.agent, task, &creation.choice)?;
    match plan.target {
        Target::Existing(key) => {
            let c = checked(&root, &project, key)?;
            launch(&mut core, &c.path, argv, env).map(Answer::Opened)
        }
        Target::New { base, name } => {
            if !creation.copies_checked && let Some(saved) = &call.saved {
                let title = if saved.title.is_empty() { &name } else { &saved.title };
                if let Some(opened) = crate::projects::in_each(&mut core, &saved.id, title, base, &plan.agent) {
                    return opened.map(Answer::Opened);
                }
            }
            // Copies too large for the wait are refused before anything is
            // made, from a phone of an older kind too. Its answer holds no
            // words, only what kind of trouble it is: the project's page
            // tells why.
            let main = project.checkouts.iter().find(|c| c.main).map_or(root.as_str(), |c| &c.path);
            if !creation.copies_checked && crate::projects::bring::ready(Path::new(main)).is_err() {
                return Err(Issue::Broken);
            }
            let choice = creation.choice.clone();
            let first = crate::projects::First {
                agent: &plan.agent, executable: if plan.agent.is_empty() { "" } else { &argv[0] }, task, choice: &choice,
            };
            if let Some(saved) = &call.saved {
                let destination = format!("{}/{}", project.destination, name);
                crate::projects::creation_slot(&mut core, &saved.id, &destination, &saved.title, &first)?;
            }
            let created = create(&root, &project, &home, base, &name, creation)?;
            creation.head.clone_from(&created.head);
            use crate::projects::progress::{Step, goes_on};
            goes_on(Step::Copies);
            creation.incomplete = include::setup(main, &created.path).is_err();
            // The folders the project brings along, as its settings say.
            creation.unbrought = crate::projects::bring::along(Path::new(main), Path::new(&created.path));
            if creation.alone {
                return Ok(Answer::Created(created));
            }
            let made = making::Sought { dir: root.into(), path: created.path.clone().into(), work: None, branch: created.branch.clone(), head: created.head.clone(), base: None };
            let back = || {
                let stays = making::unmake(&made);
                making::after(&made.path, &made.branch, &[project.name.as_str()][..usize::from(stays)])
            };
            // From here on it is there: what was cancelled before is taken
            // back as if it could not be made.
            if !goes_on(Step::Agent) {
                creation.why = back();
                return Err(Issue::Check);
            }
            // Before its row stands in a list, which says so then.
            if let Some(key) = &creation.with {
                creation.unnoted = crate::projects::abreast::note(key, &created.path).err().unwrap_or_default();
            }
            if let Some(saved) = call.saved {
                use crate::projects::begin::first::{branch, says};
                says(&mut core, &plan.agent, &branch(&created.branch, &created.path, creation.called.as_ref()));
                return crate::projects::open_created(&mut core, &saved.id, created, &first, &saved.title).map_err(|(issue, untaken)| {
                    // It is in no list, where a person would find it, and
                    // would be in the way of the same name asked for again.
                    if let Some(why) = untaken {
                        creation.why = format!("{why} {}", back());
                    }
                    issue
                });
            }
            match launch(&mut core, &created.path, argv, env) {
                Ok(id) => Ok(Answer::Opened(id)),
                Err(Issue::Launch) => Ok(Answer::Created(created)),
                Err(e) => Err(e),
            }
        }
    }
}

pub fn serve(core: UnixStream, mut channel: UnixStream, call: Call) {
    let _ = std::thread::Builder::new()
        .name("workspaces".into())
        .spawn(move || {
            let _ = channel.writes_within(Some(Duration::from_secs(8)));
            let _ = wire::send(&mut channel, &encode(start(core, call, &mut Creation::default())));
        });
}

pub fn run(mut stream: UnixStream, remote: bool, call: Call) -> Result<Answer> {
    if !remote {
        return start(stream, call, &mut Creation::default());
    }
    let fail = if call.mutating() {
        Issue::Check
    } else {
        Issue::Old
    };
    stream
        .reads_within(Some(Duration::from_secs(125)))
        .map_err(|_| Issue::Offline)?;
    stream
        .writes_within(Some(Duration::from_secs(5)))
        .map_err(|_| Issue::Offline)?;
    wire::send(&mut stream, &Request::Workspace(call.clone()).encode()).map_err(|_| fail)?;
    let bytes = wire::receive(&mut stream, 6 << 20).map_err(|_| fail)?;
    decode(&bytes, &call).ok_or(fail)?
}
