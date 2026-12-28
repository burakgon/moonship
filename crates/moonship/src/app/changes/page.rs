//! The page: every file of a source, one under the other, each with its
//! head and its fold. The files are read off the window's thread, those in
//! sight first, then the others in order; a file the person goes to is read
//! before the rest.
use super::{
    Changes, Connection, File, List, View, diff::Diff, gaps::Gap, pictures::Pair, review, rows,
};
use crate::review::{Answer, Call};
use std::sync::{Arc, mpsc};

/// Sizes of the page's pieces, in points.
pub(super) const HEAD: f64 = 34.;
pub(super) const SPACE: f64 = 10.;
pub(super) const MORE: f64 = 26.;
pub(super) const SAY: f64 = 44.;
pub(super) const PICTURES: f64 = 196.;
/// Of an added or deleted file, the lines shown before "N more lines".
pub(super) const FIRST_LINES: usize = 20;
/// How many files, and how many bytes of their patches, are read before
/// any is asked for; the others are read as they come in sight.
const EAGER_FILES: usize = 400;
const EAGER_BYTES: usize = 32 << 20;

pub(super) enum Load {
    Waiting,
    Here(Arc<Diff>),
    /// Why it has no lines, in words for a person.
    Failed(&'static str),
    Pictures(Box<Pair>),
}

pub(super) struct Section {
    pub file: File,
    pub load: Load,
    pub open: bool,
    /// Of a long added or deleted file: all of it, not its first lines.
    pub whole: bool,
    pub rows: Vec<super::diff::Row>,
    pub display: rows::Display,
    /// A newer version, held while the person is at its lines.
    pub newer: Option<Arc<Diff>>,
    /// The filler's gaps under its lines, as last asked.
    pub gaps: Vec<Gap>,
}

impl Section {
    pub fn new(file: File, open: bool) -> Self {
        Self { file, load: Load::Waiting, open, whole: false, rows: Vec::new(), display: rows::Display::default(), newer: None, gaps: Vec::new() }
    }

    pub fn diff(&self) -> Option<&Arc<Diff>> {
        match &self.load {
            Load::Here(diff) => Some(diff),
            _ => None,
        }
    }

    /// An added or deleted file has one column, also where two are chosen.
    pub fn single(&self) -> bool {
        matches!(self.file.status, 'A' | 'D' | '?')
    }

    /// How many of its lines stay out of sight until "N more lines".
    pub fn hidden(&self) -> usize {
        if self.whole || !self.single() {
            return 0;
        }
        self.diff().map_or(0, |diff| diff.lines.iter().filter(|line| matches!(line.kind, super::Kind::Add | super::Kind::Remove)).count().saturating_sub(FIRST_LINES))
    }

    /// Lines added and removed, where they are known.
    pub fn counts(&self) -> Option<(usize, usize)> {
        self.diff().map(|diff| (diff.plus, diff.minus))
    }
}

/// What the reader sends back.
pub(super) enum Came {
    List(Result<Arc<List>, &'static str>),
    File(usize, Result<Diff, &'static str>),
    Pictures(usize, Box<Pair>),
    /// The list moved while its files were read: read it again.
    Stale,
    /// Every file is read.
    Done,
}

pub(super) struct Loader {
    pub rx: mpsc::Receiver<Came>,
    pub want: mpsc::Sender<usize>,
    /// It reads what was in view again.
    pub renews: bool,
}

fn ask(connection: &Connection, call: Call) -> Result<Answer, &'static str> {
    if connection.stale() || connection.retired() {
        return Err(super::LOST);
    }
    review::run(connection.stream(false).map_err(|_| super::LOST)?, connection.remote(), call)
}

/// What is said of a file that is not in what was asked for.
const UNNAMED: &str = "What changed in this file is no longer kept.";

/// The patch of one file of what `call` is of, by its way in the repository or
/// in a folder of that, read at once.
pub fn read_one(connection: &Connection, call: Call, path: &str) -> Result<String, &'static str> {
    let Answer::Files(list) = ask(connection, call.clone())? else { return Err(super::LOST) };
    let file = at(list.files.iter().map(|file| file.path.as_str()), path).map(|at| &list.files[at]).ok_or(UNNAMED)?;
    match ask(connection, call.select(&list, file))? {
        Answer::Preview(patch) => Ok(patch.text),
        _ => Err(super::LOST),
    }
}

/// Which of `files` is the one at `path`: itself, else the first that ends in
/// it, as a chat names a file from its own folder and not from the
/// repository's.
pub(super) fn at<'l>(files: impl Iterator<Item = &'l str> + Clone, path: &str) -> Option<usize> {
    let ends = |file: &str| file.strip_suffix(path).is_some_and(|before| before.ends_with('/'));
    files.clone().position(|file| file == path).or_else(|| files.clone().position(ends))
}

/// Starts reading a source: its list, where it is not known, then its
/// files.
/// The files in `whole` are read whole, as "N unchanged lines" asked.
pub(super) fn start(view: View, connection: Connection, call: Call, known: Option<Arc<List>>, renews: bool, whole: std::collections::HashSet<String>) -> Option<Loader> {
    let (tx, rx) = mpsc::channel();
    let (want, wanted) = mpsc::channel::<usize>();
    let wake = view.waker();
    let work = move || {
        let send = |came: Came| {
            let sent = tx.send(came).is_ok();
            wake.wake();
            sent
        };
        let list = match known {
            Some(list) => list,
            None => match ask(&connection, call.clone()) {
                Ok(Answer::Files(list)) => {
                    let list = Arc::new(list);
                    if !send(Came::List(Ok(list.clone()))) {
                        return;
                    }
                    list
                }
                Ok(_) => {
                    send(Came::List(Err(super::LOST)));
                    return;
                }
                Err(reason) => {
                    send(Came::List(Err(reason)));
                    return;
                }
            },
        };
        let count = list.files.len();
        let mut done = vec![false; count];
        let (mut files, mut bytes) = (0usize, 0usize);
        loop {
            // What the person goes to comes first.
            let mut next = None;
            loop {
                match wanted.try_recv() {
                    Ok(at) if at < count && !done[at] => {
                        next = Some(at);
                        break;
                    }
                    Ok(_) => {}
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            }
            if !done.contains(&false) {
                send(Came::Done);
                return;
            }
            if next.is_none() && files < EAGER_FILES && bytes < EAGER_BYTES {
                next = done.iter().position(|done| !done);
            }
            let at = match next {
                Some(at) => at,
                None => match wanted.recv() {
                    Ok(at) if at < count && !done[at] => at,
                    Ok(_) => continue,
                    Err(_) => return,
                },
            };
            done[at] = true;
            files += 1;
            let Some(file) = list.files.get(at).cloned() else { continue };
            let shaped = if whole.contains(&file.path) { call.clone().shaped(call.shape() | review::WHOLE) } else { call.clone() };
            let chosen = shaped.select(&list, &file);
            let came = match ask(&connection, chosen.clone()) {
                Ok(Answer::Preview(patch)) => {
                    bytes += patch.text.len();
                    Came::File(at, Diff::read(patch))
                }
                Ok(_) => Came::File(at, Err(super::LOST)),
                Err(review::STALE) => {
                    send(Came::Stale);
                    return;
                }
                Err(reason) if super::pictures::picture_name(&file.path) && super::pictures::no_lines(reason) => {
                    Came::Pictures(at, Box::new(super::pictures::read(&file, |after| ask(&connection, chosen.clone().asking(review::Ask::Picture { after })))))
                }
                Err(reason) => Came::File(at, Err(reason)),
            };
            if !send(came) {
                return;
            }
        }
    };
    let loader = std::thread::Builder::new().name("diff-page".into()).spawn(work).ok()?;
    drop(loader);
    Some(Loader { rx, want, renews })
}

/// A piece of the page, laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    Head(usize),
    /// A band of a file's code: its index in the file's display.
    Band(usize, usize),
    /// "N more lines" of a long added or deleted file.
    More(usize, usize),
    /// Why a file has no lines, or that it is read.
    Say(usize),
    Pictures(usize),
    /// A gap the filler draws in: the file, and which of its gaps.
    Gap(usize, usize),
    /// After the last file: the next repository with changes.
    Next,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Slot {
    /// From the page's top, in points.
    pub y: f64,
    pub height: f64,
    pub piece: Piece,
}

#[derive(Default)]
pub(super) struct Layout {
    pub slots: Vec<Slot>,
    pub height: f64,
    /// Where each file's head is among the slots.
    pub heads: Vec<usize>,
    /// Where each band of each file's code is among them.
    pub bands: Vec<Vec<usize>>,
}

impl Layout {
    /// The first slot that reaches below `y`.
    pub fn at(&self, y: f64) -> usize {
        self.slots.partition_point(|slot| slot.y + slot.height <= y)
    }

    pub fn top_of(&self, file: usize) -> f64 {
        self.heads.get(file).and_then(|&at| self.slots.get(at)).map_or(0., |slot| slot.y)
    }

    /// Where a band of a file's code is.
    pub fn band(&self, file: usize, band: usize) -> Option<&Slot> {
        self.slots.get(*self.bands.get(file)?.get(band)?)
    }

    /// The file whose piece is at `y` from the page's top.
    pub fn file_at(&self, y: f64) -> Option<usize> {
        let at = self.at(y).min(self.slots.len().checked_sub(1)?);
        Some(match self.slots[at].piece {
            Piece::Head(f) | Piece::Band(f, _) | Piece::More(f, _) | Piece::Say(f) | Piece::Pictures(f) | Piece::Gap(f, _) => f,
            Piece::Next => self.heads.len().checked_sub(1)?,
        })
    }
}

impl Changes {
    /// Lays every file out under the one before it: its head, then, open,
    /// its lines with the filler's gaps under theirs, its pictures, or why
    /// it has none.
    pub(super) fn lay_out(&mut self, room: rows::Room, line: f64) {
        let mut layout = Layout::default();
        let mut y = 0.;
        for (at, section) in self.sections.iter_mut().enumerate() {
            layout.heads.push(layout.slots.len());
            layout.bands.push(Vec::new());
            layout.slots.push(Slot { y, height: HEAD, piece: Piece::Head(at) });
            y += HEAD;
            if section.open {
                let here = section.diff().cloned();
                let silent = here.as_ref().is_some_and(|diff| (0..diff.lines.len()).all(|at| diff.silent(at)));
                match (&here, &section.load) {
                    (Some(_), _) if silent => {
                        layout.slots.push(Slot { y, height: SAY, piece: Piece::Say(at) });
                        y += SAY;
                    }
                    (Some(diff), _) => {
                        let room = rows::Room { paired: room.paired && !section.single(), ..room };
                        section.prepare(diff.clone(), room);
                        let hidden = section.hidden();
                        // The gaps, after the last band of their lines.
                        let mut gaps: Vec<(usize, usize)> = section
                            .gaps
                            .iter()
                            .enumerate()
                            .map(|(g, gap)| (section.display.last_band(&section.rows, gap.after as usize), g))
                            .collect();
                        gaps.sort();
                        let mut next = gaps.iter().peekable();
                        let shown_lines = if hidden > 0 { section.display.bands_for_first(diff, &section.rows, super::page::FIRST_LINES) } else { section.display.bands.len() };
                        for band in 0..shown_lines {
                            if let Some(bands) = layout.bands.last_mut() {
                                bands.push(layout.slots.len());
                            }
                            layout.slots.push(Slot { y, height: line, piece: Piece::Band(at, band) });
                            y += line;
                            while let Some(&&(after, g)) = next.peek() {
                                if after != band {
                                    break;
                                }
                                let height = section.gaps[g].height.max(0.);
                                layout.slots.push(Slot { y, height, piece: Piece::Gap(at, g) });
                                y += height;
                                next.next();
                            }
                        }
                        if hidden > 0 {
                            layout.slots.push(Slot { y, height: MORE, piece: Piece::More(at, hidden) });
                            y += MORE;
                        }
                    }
                    (None, Load::Pictures(_)) => {
                        layout.slots.push(Slot { y, height: PICTURES, piece: Piece::Pictures(at) });
                        y += PICTURES;
                    }
                    (None, _) => {
                        layout.slots.push(Slot { y, height: SAY, piece: Piece::Say(at) });
                        y += SAY;
                    }
                }
            }
            y += SPACE;
        }
        if self.onward().is_some() && !self.sections.is_empty() {
            layout.slots.push(Slot { y, height: MORE, piece: Piece::Next });
            y += MORE + SPACE;
        }
        layout.height = y;
        self.layout = layout;
    }
}

impl Section {
    /// Lays its lines out for `room`, once for each width and version.
    fn prepare(&mut self, diff: Arc<Diff>, room: rows::Room) {
        if self.display.room() == Some(room) {
            return;
        }
        if self.display.room().is_none_or(|before| before.columns != room.columns || before.wrap != room.wrap) || self.rows.is_empty() {
            self.rows = super::diff::wrap(&diff.lines, room.columns, room.wrap);
        }
        let mut display = rows::Display::align(&diff, &self.rows, room.paired);
        display.set_room(room);
        self.display = display;
    }
}
