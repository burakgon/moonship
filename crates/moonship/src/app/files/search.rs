//! Match on the client so typing never waits for the terminal's computer.
use crate::{
    app::{connection::Connection, search::fold},
    review::files::{self, Answer, Call, Catalog, Issue, Key},
};
use desktop::window::View;
use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;

pub(crate) fn parse(input: &str) -> (&str, Option<usize>) {
    let input = input.trim();
    if let Some((path, n)) = input.rsplit_once(':')
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
        && let Ok(line) = n.parse::<usize>()
        && line > 0
    {
        (path.trim_end(), Some(line))
    } else {
        (input, None)
    }
}

#[derive(Clone, Default)]
pub struct Recent(Vec<(Key, String)>);
impl Recent {
    pub fn opened(&mut self, key: Key, path: &str) {
        self.0.retain(|(k, p)| *k != key || p != path);
        self.0.insert(0, (key, path.into()));
        self.0.truncate(96);
    }
    /// Those another window opened come before the ones opened here.
    pub fn join(&mut self, others: Recent) {
        for (key, path) in others.0.into_iter().rev() {
            self.opened(key, &path);
        }
    }
    /// Those that are among the files a search looks among, by their places
    /// there.
    pub fn among(&self, among: &Among) -> Vec<usize> {
        self.0.iter().filter_map(|(key, path)| among.place(key, path)).take(12).collect()
    }
}

/// What a search looks among: the files of a folder, or those of each
/// repository of several, one after the other, with what stands before
/// their paths then.
#[derive(Clone, Default)]
pub struct Among(Vec<(String, Arc<Catalog>)>);
impl Among {
    pub fn several(lists: Vec<(String, Arc<Catalog>)>) -> Self {
        Self(lists)
    }
    /// The file of a place among all: which of the lists it is in, and its
    /// path there.
    pub fn at(&self, place: usize) -> Option<(usize, &str)> {
        let mut before = 0;
        self.0.iter().enumerate().find_map(|(n, (_, list))| {
            let path = list.paths.get(place - before);
            before += list.paths.len();
            Some((n, path?.as_str()))
        })
    }
    /// Its path as it is told: with what stands before those of its list.
    pub fn told(&self, place: usize) -> Option<Cow<'_, str>> {
        let (n, path) = self.at(place)?;
        let way = &self.0[n].0;
        Some(if way.is_empty() { path.into() } else { format!("{way}{path}").into() })
    }
    fn place(&self, project: &Key, path: &str) -> Option<usize> {
        let mut before = 0;
        for (_, list) in &self.0 {
            if list.project == *project {
                return list.paths.binary_search_by(|p| p.as_str().cmp(path)).ok().map(|at| before + at);
            }
            before += list.paths.len();
        }
        None
    }
    fn index(&self) -> Vec<Name> {
        self.0.iter().flat_map(|(way, list)| list.paths.iter().map(move |path| if way.is_empty() { Name::new(path) } else { Name::new(&format!("{way}{path}")) })).collect()
    }
}
impl From<Arc<Catalog>> for Among {
    fn from(list: Arc<Catalog>) -> Self {
        Self(vec![(String::new(), list)])
    }
}
/// How many folders of one computer are listed at a time.
const AT_ONCE: usize = 4;

/// The files of each of several folders of a computer, as each is asked for:
/// a few side by side, so that one far away is not waited for by the others.
pub(crate) fn lists(connection: &Connection, calls: Vec<Call>) -> Vec<files::Result<Catalog>> {
    let list = |call: Call| {
        let answer = connection.stream(false).map_err(|_| Issue::Offline).and_then(|stream| files::run(stream, connection.remote(), call));
        answer.and_then(|answer| if let Answer::List(catalog) = answer { Ok(catalog) } else { Err(Issue::Changed) })
    };
    let mut lists = Vec::with_capacity(calls.len());
    for calls in calls.chunks(AT_ONCE) {
        std::thread::scope(|scope| {
            let asked: Vec<_> = calls.iter().map(|call| scope.spawn(|| list(call.clone()))).collect();
            lists.extend(asked.into_iter().map(|one| one.join().unwrap_or(Err(Issue::Unknown))));
        });
    }
    lists
}

struct Name {
    path: String,
    base: usize,
}
impl Name {
    fn new(text: &str) -> Self {
        let path = fold(text);
        let base = path.rfind('/').map_or(0, |pos| pos + 1);
        Self { path, base }
    }
    fn score(&self, q: &str) -> Option<(u8, usize)> {
        let base = &self.path[self.base..];
        if self.path == q {
            return Some((0, 0));
        }
        if base == q {
            return Some((1, 0));
        }
        if base.starts_with(q) {
            return Some((2, base.len() - q.len()));
        }
        if let Some(at) = base.find(q) {
            return Some((3, at));
        }
        if let Some(at) = self.path.find(q) {
            return Some((4, at));
        }
        // Prefer consecutive letters and starts of words to scattered letters.
        let mut rest = self.path.as_str();
        let (mut gap, mut extra) = (0, 0);
        for ch in q.chars().filter(|c| !c.is_whitespace()) {
            let i = rest.find(ch)?;
            if i > 0 {
                let boundary = matches!(rest.as_bytes()[i - 1], b'/' | b'.' | b'_' | b'-' | b' ');
                extra += if boundary { 1 } else { 7 };
                gap += i;
            }
            rest = &rest[i + ch.len_utf8()..];
        }
        Some((5, gap + extra))
    }
}
struct Query {
    key: u64,
    text: String,
    recents: Vec<usize>,
}
struct Hits {
    key: u64,
    paths: Vec<usize>,
}
fn find(index: &[Name], q: &Query, latest: &AtomicU64) -> Option<Hits> {
    let needle = fold(parse(&q.text).0.trim_start_matches("./"));
    let paths = if needle.is_empty() {
        let mut indices = q.recents.clone();
        indices.extend((0..index.len()).filter(|i| !q.recents.contains(i)));
        indices
    } else {
        let mut ranks = vec![];
        for (i, item) in index.iter().enumerate() {
            if i % 512 == 0 && latest.load(Ordering::Relaxed) != q.key {
                return None;
            }
            if let Some((group, score)) = item.score(&needle) {
                let recent = q.recents.iter().position(|&r| r == i).unwrap_or(12);
                ranks.push((
                    group,
                    recent as u8,
                    score as u32,
                    item.path.matches('/').count() as u32,
                    i as u32,
                ))
            }
        }
        if latest.load(Ordering::Relaxed) != q.key {
            return None;
        }
        ranks.sort_unstable();
        ranks.into_iter().map(|v| v.4 as usize).collect()
    };
    Some(Hits { key: q.key, paths })
}
pub(crate) struct Search {
    latest: Arc<AtomicU64>,
    query: mpsc::Sender<Query>,
    reply: mpsc::Receiver<Hits>,
    pub waiting: bool,
}
impl Drop for Search {
    fn drop(&mut self) {
        self.latest.fetch_add(1, Ordering::Relaxed);
    }
}
impl Search {
    pub fn new(view: View, among: Among) -> Option<Self> {
        let waker = view.waker();
        let (send, recv) = mpsc::channel::<Query>();
        let (tx, reply) = mpsc::channel();
        let latest = Arc::new(AtomicU64::new(0));
        let wanted = latest.clone();
        std::thread::Builder::new()
            .name("file-search".into())
            .spawn(move || {
                let index = among.index();
                while let Ok(mut q) = recv.recv() {
                    while let Ok(next) = recv.try_recv() {
                        q = next
                    }
                    if let Some(hits) = find(&index, &q, &wanted)
                        && q.key == wanted.load(Ordering::Relaxed)
                    {
                        if tx.send(hits).is_err() {
                            break;
                        }
                        waker.wake()
                    }
                }
            })
            .ok()?;
        Some(Self {
            latest,
            query: send,
            reply,
            waiting: false,
        })
    }
    pub fn filter(&mut self, text: &str, recents: &[usize]) -> bool {
        let key = self.latest.fetch_add(1, Ordering::Relaxed) + 1;
        self.waiting = self
            .query
            .send(Query {
                key,
                text: text.to_owned(),
                recents: recents.to_vec(),
            })
            .is_ok();
        self.waiting
    }
    pub fn ready(&mut self) -> Option<Vec<usize>> {
        while let Ok(h) = self.reply.try_recv() {
            if self.latest.load(Ordering::Relaxed) == h.key {
                self.waiting = false;
                return Some(h.paths);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rank_file_before_directory_then_recent_files_in_this_checkout() {
        let c = Catalog {
            root: "/test".into(),
            git: true,
            project: [5; 32],
            paths: [
                "README",
                "a/test.rs",
                "b/test.rs",
                "src/test.rs/demo",
                "src/tést/ok",
                "src/İçerik.swift",
                "test.rs",
            ]
            .map(str::to_owned)
            .to_vec(),
            ..Catalog::default()
        };
        let mut recent = Recent::default();
        recent.opened(c.project, "b/test.rs");
        recent.opened([8; 32], "a/test.rs");
        let index = c.paths.iter().map(|p| Name::new(p)).collect::<Vec<_>>();
        let search = |q: &str| {
            find(
                &index,
                &Query {
                    key: 7,
                    text: q.into(),
                    recents: recent.among(&Arc::new(c.clone()).into()),
                },
                &AtomicU64::new(7),
            )
            .unwrap()
            .paths
        };
        assert_eq!(search(""), [2, 0, 1, 3, 4, 5, 6]);
        assert_eq!(search("test.rs:87"), [6, 2, 1, 3]);
        assert_eq!(search("icerik"), [5]);
        assert!(search("./src/io").is_empty());
        assert_eq!(search("rdm"), [0, 3]);
        assert_eq!(search("b/tsrs"), [2]);
        assert_eq!(parse(" name:part:53 "), ("name:part", Some(53)));
        assert_eq!(parse("abc:0"), ("abc:0", None));
        assert_eq!(parse("a:x"), ("a:x", None));
        assert_eq!(parse(":99"), ("", Some(99)))
    }
    #[test]
    fn looks_among_the_files_of_several_repositories_by_the_way_to_each() {
        let list = |project: u8, paths: &[&str]| Arc::new(Catalog { project: [project; 32], paths: paths.iter().map(|path| (*path).to_owned()).collect(), ..Catalog::default() });
        let among = Among::several(vec![("web/".into(), list(1, &["README.md", "src/app.ts"])), ("docs/".into(), list(2, &[])), ("server/".into(), list(3, &["README.md", "src/app.rs", "src/web.rs"]))]);
        let told = |places: Vec<usize>| places.into_iter().map(|place| among.told(place).unwrap().into_owned()).collect::<Vec<_>>();
        assert_eq!([among.at(1), among.at(2), among.at(4), among.at(5)], [Some((0, "src/app.ts")), Some((2, "README.md")), Some((2, "src/web.rs")), None]);
        let mut recent = Recent::default();
        recent.opened([1; 32], "src/app.ts");
        recent.opened([3; 32], "README.md");
        // One of the same path in another project is not one of these.
        recent.opened([9; 32], "src/web.rs");
        assert_eq!(told(recent.among(&among)), ["server/README.md", "web/src/app.ts"]);
        let search = |text: &str| told(find(&among.index(), &Query { key: 1, text: text.into(), recents: vec![] }, &AtomicU64::new(1)).unwrap().paths);
        assert_eq!(search("app"), ["web/src/app.ts", "server/src/app.rs"]);
        assert_eq!(search("server/readme"), ["server/README.md"]);
        // A file of the name comes before all those of the repository.
        assert_eq!(search("web")[..2], ["server/src/web.rs", "web/README.md"]);
    }
    #[test]
    fn abandons_results_of_an_older_query() {
        assert!(
            find(
                &[Name::new("abc")],
                &Query {
                    key: 3,
                    text: "a".into(),
                    recents: vec![]
                },
                &AtomicU64::new(4)
            )
            .is_none()
        )
    }
}
