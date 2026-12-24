//! Match on the client so typing never waits for the terminal's computer.
use crate::{
    app::search::fold,
    review::files::{Catalog, Key},
};
use desktop::window::View;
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
    pub fn in_project(&self, c: &Catalog) -> Vec<usize> {
        self.0
            .iter()
            .filter_map(|(key, path)| {
                (*key == c.project)
                    .then(|| c.paths.binary_search(path).ok())
                    .flatten()
            })
            .take(12)
            .collect()
    }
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
    pub fn new(view: View, c: Arc<Catalog>) -> Option<Self> {
        let waker = view.waker();
        let (send, recv) = mpsc::channel::<Query>();
        let (tx, reply) = mpsc::channel();
        let latest = Arc::new(AtomicU64::new(0));
        let wanted = latest.clone();
        std::thread::Builder::new()
            .name("file-search".into())
            .spawn(move || {
                let index = c.paths.iter().map(|p| Name::new(p)).collect::<Vec<_>>();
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
                    recents: recent.in_project(&c),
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
