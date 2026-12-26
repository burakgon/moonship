//! Recognize ordinary checkouts and linked worktrees without starting git
//! processes. Host clients resolve project names on demand. The Core
//! watches only HEAD while a client is following the Sidebar.
use super::catalog::path_ok;
use crate::sys::{self, document};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime};

/// Find the nearest checkout only once, at launch. A later `cd` or a
/// parent folder gaining a repository must not transfer an existing card.
pub(super) fn folder(path: &Path) -> &Path {
    nearest(path).unwrap_or(path)
}

/// The checkout that `path` is in, where it is in one.
pub(super) fn nearest(path: &Path) -> Option<&Path> {
    path.ancestors().find(|p| checkout(p))
}

fn checkout(path: &Path) -> bool {
    let marker = path.join(".git");
    let Ok(meta) = marker.symlink_metadata() else {
        return false;
    };
    let git = if meta.is_dir() {
        marker
    } else if meta.is_file() && meta.len() <= 4096 {
        let Ok(dir) = document::folder(path) else {
            return false;
        };
        let Some(git) = read(&dir, ".git").and_then(|s| private(path, &s)) else {
            return false;
        };
        git
    } else {
        return false;
    };
    git.join("HEAD").symlink_metadata().is_ok_and(|m| m.is_file())
}

fn private(path: &Path, marker: &str) -> Option<PathBuf> {
    let target = marker.strip_prefix("gitdir: ").filter(|s| !s.is_empty())?;
    path.join(target).canonicalize().ok()
}

fn line(file: &File) -> Option<String> {
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > 4096 {
        return None;
    }
    let mut text = String::new();
    file.take(4097).read_to_string(&mut text).ok()?;
    let text = text.trim_end_matches(['\r', '\n']);
    super::valid_label(text, 4096).then(|| text.into())
}

fn read(dir: &File, name: &str) -> Option<String> {
    line(&document::read(dir, name).ok()?)
}

fn branch(head: &File) -> Option<String> {
    let head = line(head)?;
    if let Some(branch) = head.strip_prefix("ref: refs/heads/") {
        return (!branch.is_empty()).then(|| branch.to_owned());
    }
    // A detached HEAD still names a usable checkout. A leftover .git
    // directory without a valid HEAD should not offer Git actions.
    (matches!(head.len(), 40 | 64) && head.bytes().all(|c| c.is_ascii_hexdigit())).then(String::new)
}

fn current(dir: &File) -> Option<String> {
    branch(&document::read(dir, "HEAD").ok()?)
}

fn git_dir(path: &Path) -> Option<(File, Option<PathBuf>)> {
    let dir = document::folder(path).ok()?;
    let git = document::read(&dir, ".git").ok()?;
    if git.metadata().ok()?.is_dir() {
        return Some((git, None));
    }
    let private = private(path, &line(&git)?)?;
    Some((document::folder(&private).ok()?, Some(private)))
}

/// A .git file can also point at a submodule's private Git directory.
/// Only a worktree with a matching backlink shares its main project.
pub(super) fn describe(folder: &str) -> Option<(String, String)> {
    let path = Path::new(folder);
    let (dir, private) = git_dir(path)?;
    let main = || -> Option<String> {
        let private = private.as_ref()?;
        let backlink = private.join(read(&dir, "gitdir")?).canonicalize().ok()?;
        if backlink != path.join(".git") {
            return None;
        }
        let common = private.join(read(&dir, "commondir")?).canonicalize().ok()?;
        if private.parent()? != common.join("worktrees") || !common.ends_with(".git") {
            return None;
        }
        let root = common.parent()?.to_str()?;
        path_ok(root).then(|| root.to_owned())
    };
    Some((main().unwrap_or_else(|| folder.into()), current(&dir)?))
}

/// The folder of the project that `folder` is of by itself: the main
/// checkout of its repository, or itself where it has no Git. None where
/// nobody can tell now, for it is away, or the repository of the worktree in
/// it is.
pub(super) fn project(folder: &str) -> Option<String> {
    let own = || match Path::new(folder).join(".git").symlink_metadata() {
        Ok(git) => git.is_dir(),
        Err(why) => why.kind() == std::io::ErrorKind::NotFound && Path::new(folder).is_dir(),
    };
    describe(folder).map(|(root, _)| root).or_else(|| own().then(|| folder.to_owned()))
}

/// Where Git keeps the repository that `folder` is a checkout of: its own Git
/// folder, or of a worktree the one it shares with others.
fn common(folder: &str) -> Option<PathBuf> {
    let path = Path::new(folder);
    match git_dir(path)? {
        (_, None) => path.join(".git").canonicalize().ok(),
        (dir, Some(private)) => {
            let common = private.join(read(&dir, "commondir")?).canonicalize().ok()?;
            let backlink = private.join(read(&dir, "gitdir")?).canonicalize().ok()?;
            (backlink == path.join(".git") && private.parent()? == common.join("worktrees")).then_some(common)
        }
    }
}

/// Whether `folder` is a worktree that Git keeps beside a main checkout or in
/// a bare repository.
pub(super) fn linked(folder: &str) -> bool {
    matches!(git_dir(Path::new(folder)), Some((dir, Some(_))) if document::read(&dir, "commondir").is_ok())
}

/// Whether both are checkouts of one repository.
pub(super) fn same_repository(folder: &str, other: &str) -> bool {
    common(folder).is_some_and(|kept| common(other) == Some(kept))
}

/// Whether `folder` is a worktree of the repository that `source` is a
/// checkout of. That one can be a worktree itself, of a repository that is
/// kept bare: then neither says a project's folder, and Git keeps both in one
/// place.
pub(super) fn worktree_of(folder: &str, source: &str) -> bool {
    folder != source && linked(folder) && same_repository(folder, source)
}

/// The folders of the worktrees that the repository in `folder` keeps, also of
/// those that look for it somewhere else since it was moved.
pub(super) fn worktrees(folder: &str) -> Vec<String> {
    let all = common(folder).and_then(|kept| std::fs::read_dir(kept.join("worktrees")).ok());
    let place = |kept: PathBuf| kept.join(read(&document::folder(&kept).ok()?, "gitdir")?).parent()?.to_str().map(str::to_owned);
    all.into_iter().flatten().flatten().filter_map(|kept| place(kept.path())).collect()
}

/// When Git made the worktree in `folder`: it writes down its repository
/// then, and never again.
pub(super) fn made_at(folder: &str) -> Option<(i64, i64)> {
    let (dir, _) = git_dir(Path::new(folder))?;
    let meta = document::read(&dir, "commondir").ok()?.metadata().ok()?;
    Some((meta.mtime(), meta.mtime_nsec()))
}

/// The folder of the repository that `folder` is a submodule of, where it
/// is one: Git keeps a submodule's Git folder within that one's.
pub(super) fn submodule_of(folder: &str) -> Option<String> {
    let (_, private) = git_dir(Path::new(folder))?;
    let private = private?;
    let git = private.ancestors().find(|path| path.ends_with(".git"))?;
    let within: Vec<&str> = private.strip_prefix(git).ok()?.iter().filter_map(|part| part.to_str()).collect();
    // Of a worktree of the outer one they stand in the worktree's own.
    matches!(within.as_slice(), ["modules", _, ..] | ["worktrees", _, "modules", ..]).then(|| git.parent()?.to_str().map(str::to_owned))?
}

/// The HEAD of a checkout, as a thread read it. HEAD itself is watched: even a
/// prompt can touch index.lock without the branch changing.
struct Head {
    file: File,
    /// Which file it is: Git replaces it whole.
    which: (u64, u64),
    /// When it was put there.
    since: SystemTime,
    name: String,
}

impl Head {
    fn read(folder: &Path) -> Option<Self> {
        let (dir, _) = git_dir(folder)?;
        let file = document::read(&dir, "HEAD").ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > 4096 {
            return None;
        }
        let since = SystemTime::UNIX_EPOCH + Duration::new(meta.ctime().max(0) as u64, meta.ctime_nsec().max(0) as u32);
        Some(Self { name: branch(&file).unwrap_or_default(), which: (meta.dev(), meta.ino()), since, file })
    }

    fn watch(&self, queue: &sys::Kqueue) -> bool {
        let events = sys::NOTE_DELETE | sys::NOTE_WRITE | sys::NOTE_RENAME | sys::NOTE_REVOKE;
        queue.change(self.file.as_raw_fd() as usize, sys::EVFILT_VNODE, sys::EV_ADD | sys::EV_CLEAR, events).is_ok()
    }

    fn stop(&self, queue: &sys::Kqueue) {
        let _ = queue.change(self.file.as_raw_fd() as usize, sys::EVFILT_VNODE, sys::EV_DELETE, 0);
    }
}

/// A folder whose branch is followed.
struct Folder {
    /// The checkout may be around it: a temp project's folder.
    within: bool,
    open: bool,
    head: Option<Head>,
    /// A thread is to look at it.
    due: bool,
    /// How many looks in a row found another HEAD than the one watched.
    found: u8,
    /// When the first look was due: who is told of the folder then reads its
    /// branch, so that only a later one is news.
    first: Option<SystemTime>,
}

/// The clock by which the system stamps files may be this far behind.
const COARSE: Duration = Duration::from_millis(10);

impl Folder {
    fn new(within: bool, open: bool) -> Self {
        Self { within, open, head: None, due: true, found: 0, first: Some(SystemTime::now()) }
    }

    /// Something may have happened there.
    fn moved(&mut self) {
        (self.due, self.found) = (true, 0);
    }

    /// Takes the HEAD that a thread read now: whether there is news of the
    /// branch.
    fn takes(&mut self, queue: &sys::Kqueue, now: Option<Head>) -> bool {
        let before = self.head.as_ref().map(|head| head.name.clone());
        match (&mut self.head, now) {
            // The file that is watched stands there still.
            (Some(was), Some(now)) if was.which == now.which => was.name = now.name,
            (_, now) => {
                let read = now.is_some();
                let next = now.filter(|now| now.watch(queue));
                if let Some(was) = std::mem::replace(&mut self.head, next) {
                    was.stop(queue);
                }
                // Git may have replaced it again before it was watched, which
                // one more look tells. A burst takes a few of them; a drive
                // that gives a file another number each time has an end too.
                self.found += 1;
                self.due |= read && self.found < if self.head.is_some() { 100 } else { 2 };
            }
        }
        match self.first.take() {
            Some(first) => self.head.as_ref().is_some_and(|head| head.since + COARSE >= first),
            None => self.head.as_ref().map(|head| &head.name) != before.as_ref(),
        }
    }
}

/// The branches of the folders in the list, while anybody follows it. The
/// Core only watches the files: a thread for each folder opens and reads
/// them, since one on a drive that does not answer would hold up every
/// Terminal.
pub(super) struct Heads {
    pub following: bool,
    folders: BTreeMap<String, Folder>,
    /// Those that a thread looks at now, for as long as that takes.
    looking: BTreeSet<String>,
    tell: Sender<(String, Option<Head>)>,
    told: Receiver<(String, Option<Head>)>,
    /// Where the Core hears of them, and where a thread says that it is done.
    wake: Option<(UnixStream, Arc<UnixStream>)>,
}

impl Default for Heads {
    fn default() -> Self {
        let (tell, told) = channel();
        Self { following: false, folders: BTreeMap::new(), looking: BTreeSet::new(), tell, told, wake: None }
    }
}

impl Heads {
    /// Where the Core hears that a thread is done, for its queue. Without it
    /// no folder is looked at.
    pub fn ear(&mut self) -> Option<RawFd> {
        let (ours, theirs) = UnixStream::pair().ok()?;
        ours.set_nonblocking(true).and(theirs.set_nonblocking(true)).ok()?;
        let fd = ours.as_raw_fd();
        self.wake = Some((ours, Arc::new(theirs)));
        Some(fd)
    }

    /// Follows these folders, each with whether the checkout may be around
    /// it and whether anything is open there. Plain ones are remembered too:
    /// opening one again may discover a checkout created since the card was
    /// saved.
    pub fn refresh<'a>(&mut self, queue: &sys::Kqueue, following: bool, folders: impl Iterator<Item = (&'a str, bool, bool)>) {
        const LIMIT: usize = 64;
        self.following = following;
        let mut wanted: BTreeMap<&str, (bool, bool)> = folders.take(if following { LIMIT } else { 0 }).map(|(path, within, open)| (path, (within, open))).collect();
        self.folders.retain(|path, folder| {
            let Some((within, open)) = wanted.remove(path.as_str()) else {
                if let Some(head) = &folder.head {
                    head.stop(queue);
                }
                return false;
            };
            if open && !folder.open {
                folder.moved();
            }
            (folder.within, folder.open) = (within, open);
            true
        });
        self.folders.extend(wanted.into_iter().map(|(path, (within, open))| (path.to_owned(), Folder::new(within, open))));
        self.look();
    }

    /// Something happened to the HEAD that `fd` is. A zero descriptor means
    /// a batch of changes.
    pub fn moved(&mut self, fd: RawFd) {
        for folder in self.folders.values_mut() {
            if folder.head.as_ref().is_some_and(|head| fd == 0 || head.file.as_raw_fd() == fd) {
                folder.moved();
            }
        }
        self.look();
    }

    /// Takes what the threads read: whether there is news of a branch.
    pub fn seen(&mut self, queue: &sys::Kqueue) -> bool {
        if let Some((ours, _)) = &self.wake {
            let mut ours: &UnixStream = ours;
            while matches!(ours.read(&mut [0; 64]), Ok(1..)) {}
        }
        let mut news = false;
        while let Ok((path, head)) = self.told.try_recv() {
            self.looking.remove(&path);
            // Nobody may follow it any more.
            if let Some(folder) = self.folders.get_mut(&path) {
                news |= folder.takes(queue, head);
            }
        }
        self.look();
        news
    }

    /// Has a thread look at each folder that is due, but for one that is
    /// being looked at.
    fn look(&mut self) {
        let Some((_, wake)) = &self.wake else { return };
        for (path, folder) in &mut self.folders {
            if !folder.due || self.looking.contains(path) {
                continue;
            }
            let (at, within, tell, wake) = (path.clone(), folder.within, self.tell.clone(), wake.clone());
            let look = move || {
                let path = Path::new(&at);
                let head = Head::read(if within { self::folder(path) } else { path });
                let _ = tell.send((at, head));
                let _ = (&*wake).write(&[0]);
            };
            if std::thread::Builder::new().name("branch".into()).spawn(look).is_ok() {
                folder.due = false;
                self.looking.insert(path.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_is_news_whenever_its_head_was_replaced_since_the_list_was_told() {
        // Folders are followed by their real path, which has no link in it.
        let at = std::env::temp_dir().canonicalize().unwrap().join(format!("moonship-heads-{}", std::process::id()));
        let git = at.join(".git");
        std::fs::create_dir_all(&git).unwrap();
        let switch = |branch: &str| {
            std::fs::write(git.join("HEAD.lock"), format!("ref: refs/heads/{branch}\n")).unwrap();
            std::fs::rename(git.join("HEAD.lock"), git.join("HEAD")).unwrap();
        };
        let queue = sys::Kqueue::new().unwrap();
        let mut events = [sys::Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 }; 64];
        let quiet = || std::thread::sleep(Duration::from_millis(50));
        // As a thread was asked for a look, and is done with it.
        let look = |folder: &mut Folder, head: Option<Head>| {
            assert!(std::mem::take(&mut folder.due), "nobody asked for a look");
            folder.takes(&queue, head)
        };
        switch("main");
        quiet();
        // Who is told of the folder reads its branch then.
        let mut folder = Folder::new(false, true);
        assert!(!look(&mut folder, Head::read(&at)) && !look(&mut folder, Head::read(&at)) && !folder.due);
        // Every later one is told, once.
        for branch in ["fix", "main"] {
            switch(branch);
            let fd = folder.head.as_ref().unwrap().file.as_raw_fd();
            let n = queue.wait(&mut events, Some(Duration::from_secs(10))).unwrap();
            assert!(events[..n].iter().any(|event| event.filter == sys::EVFILT_VNODE && event.ident as RawFd == fd), "{branch}: {n}");
            folder.moved();
            assert!(look(&mut folder, Head::read(&at)) && !look(&mut folder, Head::read(&at)) && !folder.due, "{branch}");
        }
        // Written anew with the same branch it is no news.
        switch("main");
        folder.moved();
        assert!(!look(&mut folder, Head::read(&at)) && !look(&mut folder, Head::read(&at)) && !folder.due);
        // So is one replaced between the list and the first look, and one
        // replaced while a thread had read it already.
        let mut folder = Folder::new(false, true);
        switch("early");
        assert!(look(&mut folder, Head::read(&at)));
        quiet();
        let mut folder = Folder::new(false, true);
        let read = Head::read(&at);
        switch("between");
        assert!(!look(&mut folder, read) && look(&mut folder, Head::read(&at)) && !look(&mut folder, Head::read(&at)) && !folder.due);
        // And that it is no checkout any more.
        std::fs::remove_dir_all(&git).unwrap();
        folder.moved();
        assert!(look(&mut folder, Head::read(&at)) && !folder.due && folder.head.is_none());
        std::fs::remove_dir_all(&at).unwrap();
    }
}
