//! The query stays in this window. A worker reads only selected patches
//! from the current, filtered list and reuses them while the bar is open.
use super::{Answer, Call, Changes, Connection, Diff, File, Kind, TextField, View, fold, review};
use std::{
    collections::BTreeMap,
    ops::Range,
    sync::{Arc, mpsc},
};

const MAX_MATCHES: usize = 10_000;
const BUDGET: usize = 24 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Hit {
    pub file: usize,
    pub line: usize,
    pub span: Range<usize>,
}

fn search_line(text: &str, term: &str, mut add: impl FnMut(Range<usize>) -> bool) {
    let normalized = fold(text);
    if !normalized.contains(term) {
        return;
    }
    if text.is_ascii() {
        for (at, part) in normalized.match_indices(term) {
            if !add(at..at + part.len()) {
                break;
            }
        }
        return;
    }
    // A match in folded text must address the *original* character, even
    // when lowercasing expands it or a combining accent is stripped.
    let mut offsets = Vec::new();
    let mut start = 0;
    for cluster in vt::graphemes(text) {
        offsets.extend(std::iter::repeat_n(
            start..start + cluster.len(),
            fold(cluster).len(),
        ));
        start += cluster.len();
    }
    for (i, part) in normalized.match_indices(term) {
        if let (Some(a), Some(b)) = (offsets.get(i), offsets.get(i + part.len() - 1))
            && !add(a.start..b.end)
        {
            break;
        }
    }
}
fn find(d: &Diff, file: usize, query: &str, limit: usize) -> Vec<Hit> {
    let mut hits = vec![];
    if query.is_empty() || limit == 0 {
        return hits;
    }
    for (line, row) in d.lines.iter().enumerate() {
        if matches!(row.kind, Kind::Hunk | Kind::Info) {
            continue;
        }
        search_line(&row.text, query, |span| {
            hits.push(Hit { file, line, span });
            hits.len() < limit
        });
        if hits.len() >= limit {
            break;
        }
    }
    hits
}

struct Incoming {
    file: usize,
    preview: Option<Arc<Diff>>,
    hits: Vec<Hit>,
    done: bool,
}

struct Job {
    rx: mpsc::Receiver<Incoming>,
    _alive: mpsc::Sender<()>,
}

#[derive(Default)]
struct Results {
    pages: BTreeMap<usize, Arc<Diff>>,
    hits: Vec<Hit>,
    focused: Option<usize>,
    total: usize,
    checked: usize,
    unavailable: usize,
    limited: bool,
    job: Option<Job>,
}

pub(super) struct Find {
    pub field: TextField,
    pub open: bool,
    pub typing: bool,
    pub all: bool,
    pub reveal: bool,
    results: Results,
}

impl Default for Find {
    fn default() -> Self {
        Self {
            field: TextField::new(String::new(), false),
            open: false,
            typing: false,
            all: false,
            reveal: false,
            results: Results::default(),
        }
    }
}

impl Find {
    pub fn close(&mut self) {
        self.open = false;
        self.typing = false;
        self.field.clear_composing();
        self.results = Results::default();
        self.reveal = false;
    }
    pub fn current(&self) -> Option<&Hit> {
        self.results.hits.get(self.results.focused?)
    }
    pub fn row(&self, key: usize, line: usize) -> &[Hit] {
        let h = &self.results.hits;
        let first = h.partition_point(|hit| (hit.file, hit.line) < (key, line));
        let count = h[first..].partition_point(|hit| (hit.file, hit.line) == (key, line));
        &h[first..first + count]
    }
    pub fn count(&self, file: usize) -> usize {
        let h = &self.results.hits;
        h.partition_point(|hit| hit.file <= file) - h.partition_point(|hit| hit.file < file)
    }
    pub fn status(&self) -> String {
        let r = &self.results;
        if self.field.value.is_empty() {
            return String::new();
        }
        if r.job.is_some() && r.hits.is_empty() {
            return format!("{} / {}…", r.checked, r.total);
        }
        if r.hits.is_empty() {
            return if r.limited || r.unavailable > 0 {
                "Partial"
            } else {
                "No match"
            }
            .into();
        }
        format!(
            "{} / {}{}",
            r.focused.map_or(0, |n| n + 1),
            r.hits.len(),
            if r.limited || r.unavailable > 0 {
                "+"
            } else if r.job.is_some() {
                "…"
            } else {
                ""
            }
        )
    }
    pub fn progress(&self) -> Option<String> {
        let r = &self.results;
        if !self.all || !self.open || self.field.value.is_empty() {
            return None;
        }
        if r.job.is_some() {
            return Some(format!(
                "Searching {} of {}",
                (r.checked + 1).min(r.total),
                r.total
            ));
        }
        if r.limited {
            return Some("Partial results · Filter files to narrow".into());
        }
        if r.unavailable > 0 {
            return Some(format!(
                "{} searched · {} unavailable",
                r.checked - r.unavailable,
                r.unavailable
            ));
        }
        Some(format!(
            "Searched {} change{}",
            r.checked,
            if r.checked == 1 { "" } else { "s" }
        ))
    }
}

struct Source {
    index: usize,
    call: Call,
    file: File,
}

fn load(connection: &Connection, source: &Source) -> Option<Arc<Diff>> {
    if connection.stale() || connection.retired() {
        return None;
    }
    let stream = connection.stream(false).ok()?;
    let Answer::Preview(p) = review::run(stream, connection.remote(), source.call).ok()? else {
        return None;
    };
    if p.file != source.file {
        return None;
    }
    Diff::read(p).ok().map(Arc::new)
}
fn cost(d: &Diff) -> usize {
    d.patch.text.len()
        + d.lines.iter().map(|l| l.text.capacity()).sum::<usize>()
        + d.lines.capacity() * std::mem::size_of::<super::diff::Line>()
}

impl Changes {
    pub(super) fn start_find(&mut self, view: View) {
        self.detail = true;
        self.searching = false;
        self.filter.clear_composing();
        let was_open = self.find.open;
        if self.diff.is_none() {
            self.find.all = true;
        }
        self.find.open = true;
        self.find.typing = true;
        self.find.field.select_all();
        if !was_open {
            self.scan(view)
        }
    }
    pub(super) fn scan(&mut self, view: View) {
        let mut cached = std::mem::take(&mut self.find.results.pages);
        self.find.results = Results::default();
        self.find.reveal = false;
        self.selected = None;
        self.anchor = None;
        let term = fold(&self.find.field.value);
        let Some(index) = self.current() else {
            return;
        };
        let Some(list) = &self.list else { return };
        if !self.find.open || term.is_empty() {
            self.find.results.pages = cached;
            return;
        }
        if let Some(d) = &self.diff {
            cached.insert(index, d.clone());
            if !self.find.all && d.patch.text.len() <= 64 << 10 {
                let hits = find(d, index, &term, MAX_MATCHES);
                self.find.results = Results {
                    focused: (!hits.is_empty()).then_some(0),
                    limited: hits.len() >= MAX_MATCHES,
                    hits,
                    checked: 1,
                    total: 1,
                    ..Results::default()
                };
                self.show_hit();
                return;
            }
        } else if !self.find.all || self.pending.is_some() {
            return;
        }
        let candidates: Vec<_> = self
            .filtered
            .iter()
            .enumerate()
            .filter(|(i, _)| self.find.all || *i == index)
            .map(|(index, &f)| {
                let file = &list.files[f];
                Source {
                    index,
                    call: self.call.select(list, file),
                    file: file.clone(),
                }
            })
            .collect();
        let connection = self.connection.clone();
        let wake = view.waker();
        let (tx, rx) = mpsc::channel();
        let (alive, cancel) = mpsc::channel();
        let total = candidates.len();
        self.find.results.total = total;
        self.find.results.job = Some(Job { rx, _alive: alive });
        let started = std::thread::Builder::new()
            .name("find-changes".into())
            .spawn(move || {
                let stopped = || matches!(cancel.try_recv(), Err(mpsc::TryRecvError::Disconnected));
                let mut used = 0;
                let mut waiting = true;
                let mut left = MAX_MATCHES;
                for (n, source) in candidates.into_iter().enumerate() {
                    if stopped() {
                        return;
                    }
                    let file = source.index;
                    let preview = if let Some(d) =
                        cached.remove(&file).filter(|d| d.patch.file == source.file)
                    {
                        Some(d)
                    } else {
                        // Suppress remote reads for transient keystrokes. A
                        // replacement scan closes this channel immediately.
                        if waiting {
                            waiting = false;
                            if !matches!(
                                cancel.recv_timeout(std::time::Duration::from_millis(165)),
                                Err(mpsc::RecvTimeoutError::Timeout)
                            ) {
                                return;
                            }
                        }
                        load(&connection, &source)
                    };
                    if stopped() {
                        return;
                    }
                    let mut hits = Vec::new();
                    if let Some(d) = preview.as_ref() {
                        used += cost(d);
                        hits = find(d, file, &term, left);
                        left -= hits.len();
                    }
                    let done = n + 1 == total || used >= BUDGET || left == 0;
                    if tx
                        .send(Incoming {
                            file,
                            preview,
                            hits,
                            done,
                        })
                        .is_err()
                    {
                        return;
                    }
                    wake.wake();
                    if done {
                        return;
                    }
                }
            });
        if started.is_err() {
            self.find.results.job = None;
            self.find.results.limited = true;
        }
    }
    pub(super) fn find_wake(&mut self, view: View) {
        let r = &mut self.find.results;
        let mut changed = false;
        let mut jump = false;
        while let Some(job) = &r.job {
            let msg = match job.rx.try_recv() {
                Ok(m) => m,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    r.job = None;
                    r.limited = true;
                    changed = true;
                    break;
                }
            };
            r.checked += 1;
            changed = true;
            if let Some(d) = msg.preview {
                r.pages.insert(msg.file, d);
            } else {
                r.unavailable += 1;
            }
            if r.focused.is_none() && !msg.hits.is_empty() {
                r.focused = Some(0);
                jump = true;
            }
            r.hits.extend(msg.hits);
            if msg.done {
                r.job = None;
                r.limited = r.checked < r.total || r.hits.len() >= MAX_MATCHES;
            }
        }
        if jump {
            self.show_hit();
        }
        if changed {
            view.request_frame();
        }
    }
    pub(super) fn step_hit(&mut self, backward: bool) {
        let r = &mut self.find.results;
        if r.hits.is_empty() {
            return;
        }
        let at = r.focused.unwrap_or_default();
        r.focused = Some(if backward {
            (at + r.hits.len() - 1) % r.hits.len()
        } else {
            (at + 1) % r.hits.len()
        });
        self.show_hit()
    }
    fn show_hit(&mut self) {
        let Some(hit) = self.find.current().cloned() else {
            return;
        };
        if self.current() != Some(hit.file) || self.diff.is_none() {
            let Some(d) = self.find.results.pages.get(&hit.file).cloned() else {
                return;
            };
            self.pending = None;
            self.clear_diff();
            self.file = Some(d.patch.file.clone());
            self.diff = Some(d);
            self.problem = None;
        }
        self.select(hit.line, false);
        self.find.reveal = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_original_ranges_in_normalized_unicode() {
        for (text, term, found) in [
            (
                "İSTANBUL ve İstanbul",
                "istanbul",
                vec!["İSTANBUL", "İstanbul"],
            ),
            ("Öğe Şağ Ğöl", "go l", vec![]),
            ("Öğe Şağ Ğöl", "gol", vec!["Ğöl"]),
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
