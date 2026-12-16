//! Find in what changed: first in the file in view, then in the others, as
//! one row of matches. A worker reads the files that are not here yet.
use super::{Answer, Call, Changes, Connection, Diff, File, Kind, TextField, View, fold, review};
use crate::app::search::search_line;
use std::{
    collections::BTreeMap,
    ops::Range,
    sync::{Arc, mpsc},
    time::Duration,
};

const MOST: usize = 10_000;
/// How much of other files is kept for it, in bytes.
const BUDGET: usize = 24 << 20;
/// More keys may follow before other files are read.
const PAUSE: Duration = Duration::from_millis(165);

/// A match: in which file, counted from the one find began in, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Hit {
    pub file: usize,
    pub line: usize,
    pub span: Range<usize>,
}

fn find(diff: &Diff, file: usize, query: &str, limit: usize) -> Vec<Hit> {
    let mut hits = vec![];
    for (line, row) in diff.lines.iter().enumerate() {
        if hits.len() >= limit || query.is_empty() {
            break;
        }
        if !matches!(row.kind, Kind::Hunk | Kind::Info) {
            search_line(&row.text, query, |span| {
                hits.push(Hit { file, line, span });
                hits.len() < limit
            });
        }
    }
    hits
}

struct Incoming {
    file: usize,
    page: Option<Arc<Diff>>,
    hits: Vec<Hit>,
    done: bool,
}

struct Job {
    rx: mpsc::Receiver<Incoming>,
    _alive: mpsc::Sender<()>,
}

#[derive(Default)]
struct Results {
    files: Vec<File>,
    pages: BTreeMap<usize, Arc<Diff>>,
    hits: Vec<Hit>,
    focused: Option<usize>,
    /// Not everything was looked through.
    partly: bool,
    job: Option<Job>,
}

#[derive(Default)]
pub(super) struct Find {
    pub field: TextField,
    pub open: bool,
    pub typing: bool,
    /// The match has to come in sight with the next frame.
    pub reveal: bool,
    results: Results,
}

impl Find {
    pub fn close(&mut self) {
        (self.open, self.typing, self.reveal) = (false, false, false);
        self.field.clear_composing();
        self.results = Results::default();
    }

    pub fn current(&self) -> Option<&Hit> {
        self.results.hits.get(self.results.focused?)
    }

    /// Whether another file is in view than the one it goes through.
    pub fn stale(&self, file: Option<&File>) -> bool {
        let here = self.current().map(|hit| &self.results.files[hit.file]).or(self.results.files.first());
        !self.field.value.is_empty() && here != file
    }

    /// The matches in a line of a file, in their order.
    pub fn row(&self, file: &File, line: usize) -> &[Hit] {
        let hits = &self.results.hits;
        let Some(file) = self.results.files.iter().position(|other| other == file) else { return &[] };
        let first = hits.partition_point(|hit| (hit.file, hit.line) < (file, line));
        let count = hits[first..].partition_point(|hit| (hit.file, hit.line) == (file, line));
        &hits[first..first + count]
    }

    pub fn status(&self) -> String {
        let r = &self.results;
        match (self.field.value.is_empty(), r.hits.len()) {
            (true, _) => String::new(),
            (_, 0) if r.job.is_some() => "Searching…".into(),
            (_, 0) => "No match".into(),
            (_, count) => {
                let more = if r.job.is_some() { "…" } else if r.partly { "+" } else { "" };
                format!("{} of {count}{more}", r.focused.map_or(0, |at| at + 1))
            }
        }
    }
}

fn load(connection: &Connection, call: Call, file: &File) -> Option<Arc<Diff>> {
    let stream = connection.stream(false).ok().filter(|_| !connection.stale() && !connection.retired())?;
    let Answer::Preview(patch) = review::run(stream, connection.remote(), call).ok()? else { return None };
    Diff::read(patch).ok().filter(|diff| diff.patch.file == *file).map(Arc::new)
}

fn cost(diff: &Diff) -> usize {
    let lines: usize = diff.lines.iter().map(|line| line.text.capacity() + size_of_val(line)).sum();
    diff.patch.text.len() + lines
}

impl Changes {
    pub(super) fn start_find(&mut self, view: View) {
        let open = std::mem::replace(&mut self.find.open, true);
        self.find.typing = true;
        self.find.field.select_all();
        if !open {
            self.scan(view);
        }
    }

    /// Looks for what is written now. Files read for an earlier word are
    /// not read again.
    pub(super) fn scan(&mut self, view: View) {
        let before = std::mem::take(&mut self.find.results);
        self.find.reveal = false;
        (self.selected, self.anchor) = (None, None);
        let term = fold(&self.find.field.value);
        let Some(list) = self.list.clone() else { return };
        let here = list.files.iter().position(|file| Some(file) == self.file.as_ref()).unwrap_or(0);
        let files: Vec<File> = list.files[here..].iter().chain(&list.files[..here]).cloned().collect();
        let mut pages: BTreeMap<_, _> = before
            .pages
            .into_values()
            .filter_map(|page| Some((files.iter().position(|file| *file == page.patch.file)?, page)))
            .collect();
        // What is in view is looked through at once, if it has lines.
        let hits = self.diff.as_ref().map_or_else(Vec::new, |diff| find(diff, 0, &term, MOST));
        let next = usize::from(self.diff.is_some());
        pages.extend(self.diff.clone().map(|diff| (0, diff)));
        let left = MOST - hits.len();
        let focused = (!hits.is_empty()).then_some(0);
        self.find.results = Results { files: files.clone(), pages: pages.clone(), hits, focused, partly: left == 0, job: None };
        self.show_hit();
        if term.is_empty() || files.len() <= next || left == 0 {
            return;
        }
        let (connection, call, wake) = (self.connection.clone(), self.call(), view.waker());
        let (tx, rx) = mpsc::channel();
        let (alive, gone) = mpsc::channel();
        let work = move || {
            let stopped = || matches!(gone.try_recv(), Err(mpsc::TryRecvError::Disconnected));
            let (mut used, mut left, mut waited) = (0, left, false);
            for (at, file) in files.iter().enumerate().skip(next) {
                if stopped() {
                    return;
                }
                let page = pages.remove(&at).or_else(|| {
                    if !std::mem::replace(&mut waited, true) && gone.recv_timeout(PAUSE) == Err(mpsc::RecvTimeoutError::Disconnected) {
                        return None;
                    }
                    load(&connection, call.select(&list, file), file)
                });
                let hits = page.as_ref().map_or_else(Vec::new, |page| find(page, at, &term, left));
                left -= hits.len();
                used += page.as_deref().map_or(0, cost);
                let done = at + 1 == files.len() || used >= BUDGET || left == 0;
                if stopped() || tx.send(Incoming { file: at, page, hits, done }).is_err() {
                    return;
                }
                wake.wake();
                if done {
                    return;
                }
            }
        };
        let started = std::thread::Builder::new().name("find-changes".into()).spawn(work);
        self.find.results.job = started.is_ok().then_some(Job { rx, _alive: alive });
        self.find.results.partly = started.is_err();
    }

    pub(super) fn find_wake(&mut self, view: View) {
        let r = &mut self.find.results;
        let (mut came, mut first) = (false, false);
        while let Some(job) = &r.job {
            let Incoming { file, page, hits, done } = match job.rx.try_recv() {
                Ok(incoming) => incoming,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    (r.job, r.partly, came) = (None, true, true);
                    break;
                }
            };
            came = true;
            match page {
                Some(page) => _ = r.pages.insert(file, page),
                None => r.partly = true,
            }
            if r.focused.is_none() && !hits.is_empty() {
                (r.focused, first) = (Some(0), true);
            }
            r.hits.extend(hits);
            if done {
                r.job = None;
                r.partly |= file + 1 < r.files.len() || r.hits.len() >= MOST;
            }
        }
        if first {
            self.show_hit();
        }
        if came {
            view.request_frame();
        }
    }

    pub(super) fn step_hit(&mut self, back: bool) {
        let r = &mut self.find.results;
        let count = r.hits.len();
        if count > 0 {
            let at = r.focused.unwrap_or_default();
            r.focused = Some(if back { at + count - 1 } else { at + 1 } % count);
            self.show_hit();
        }
    }

    /// Brings the match in view, with its file if it is in another one.
    fn show_hit(&mut self) {
        let Some(hit) = self.find.current() else { return };
        let Some(page) = self.find.results.pages.get(&hit.file).cloned() else { return };
        if self.diff.as_ref().is_none_or(|diff| diff.patch.file != page.patch.file) {
            self.turn_to(page);
        }
        self.find.reveal = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_original_ranges_in_normalized_unicode() {
        for (text, term, found) in [
            ("İSTANBUL ve İstanbul", "istanbul", vec!["İSTANBUL", "İstanbul"]),
            ("Öğe Şağ Ğöl", "go l", vec![]),
            ("Öğe Şağ Ğöl", "gol", vec!["Ğöl"]),
            ("HelloHello", "hello", vec!["Hello", "Hello"]),
            ("文🌙文", "文", vec!["文", "文"]),
        ] {
            let mut matches = vec![];
            search_line(text, term, |r| {
                matches.push(&text[r]);
                true
            });
            assert_eq!(matches, found);
        }
    }
}
