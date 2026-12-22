//! Find in files (⇧⌘F), in the right panel's Files (0.31): the lines of
//! the project's files that hold the words typed, by file, as they are
//! typed, and Replace. The project's computer reads them (`moonship
//! projects find`), off the window's thread: a newer search takes the place
//! of the one before, and the answer of an older one is never shown. A
//! result opens its file in the middle at its line, and the list stays.
//! Replace shows on each line what it will be, changes one line or all of
//! them (`projects replace`), and Undo or ⌘Z puts the files back.
//!
//! As Orca's content search in its right sidebar (`file-explorer/
//! content-search/SearchQueryRow.tsx`): named switches for case, whole
//! words and regular expressions, the files to read, results that stay
//! while files open; and VS Code's search view for Replace.
use super::{
    card::{Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    look::{self as the, Kind, State},
    place_keys,
    projects::Projects,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::TextField,
    theme::{Theme, scale},
};
use crate::chat::js::J;
use crate::projects::pattern::{self, Pattern};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// Sizes, in points.
const FIELD: f64 = 26.;
const SWITCH: f64 = 24.;
const STATUS: f64 = 30.;
/// One more row of the status, where it takes several.
const SAID: f64 = 17.;
const HEAD: f64 = 24.;
const ROW: f64 = 22.;
/// How long typing rests before the computer is asked.
const REST: Duration = Duration::from_millis(140);
/// The most a Replace asks in one request, in bytes of its paths.
const BATCH: usize = 24 << 10;

/// What a computer found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// The folder its paths begin at.
    pub root: String,
    pub files: Vec<Found>,
    pub lines: usize,
    pub matches: usize,
    pub complete: bool,
    pub why: String,
    pub by: String,
}

/// A file with lines that hold the words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub path: String,
    /// Lines past the most a file shows.
    pub more: usize,
    pub lines: Vec<Line>,
    /// What the file was when it was searched, for Replace; empty from a
    /// computer before 0.31.
    pub digest: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub number: usize,
    pub text: String,
    /// Where the words are in `text`, as ranges of its bytes.
    pub spots: Vec<(usize, usize)>,
}

impl Answer {
    /// What `projects find` answers, read as strictly as it is written:
    /// ranges that do not fall on characters of their line are left out.
    pub fn read(text: &str) -> Option<Answer> {
        let j = J::parse(text)?;
        let count = |key: &str| j.num(key).filter(|n| n.is_finite() && *n >= 0.).map(|n| n as usize);
        let files = j
            .arr("files")
            .iter()
            .filter_map(|file| {
                let path = file.str("path")?.to_owned();
                if path.is_empty() || path.starts_with('/') || path.chars().any(char::is_control) {
                    return None;
                }
                let lines = file
                    .arr("lines")
                    .iter()
                    .filter_map(|line| {
                        let text = line.str("text")?.to_owned();
                        let number = line.num("line").filter(|n| *n >= 1. && n.is_finite())? as usize;
                        let spots = line
                            .arr("spots")
                            .iter()
                            .filter_map(|spot| match spot.as_arr() {
                                [at, end] => {
                                    let (at, end) = (at.as_num()? as usize, end.as_num()? as usize);
                                    (at < end && text.is_char_boundary(at) && text.is_char_boundary(end) && end <= text.len()).then_some((at, end))
                                }
                                _ => None,
                            })
                            .collect();
                        Some(Line { number, text, spots })
                    })
                    .collect();
                let digest = file.str("digest").filter(|d| d.len() == 64 && d.chars().all(|c| c.is_ascii_hexdigit())).unwrap_or_default().to_owned();
                Some(Found { path, more: file.num("more").map_or(0, |n| n.max(0.) as usize), lines, digest })
            })
            .collect();
        Some(Answer { root: j.str("root").unwrap_or_default().to_owned(), files, lines: count("lines")?, matches: count("matches")?, complete: j.flag("complete"), why: j.str("why").unwrap_or_default().to_owned(), by: j.str("by").unwrap_or_default().to_owned() })
    }
}

/// Where it is looking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The Terminal whose project it is: files open through it.
    pub terminal: u32,
    pub workspace: String,
    /// The project's name, and its computer's where it is another's.
    pub title: String,
    /// Its computer has its projects still to tell: until then it goes by
    /// the id of the row that stands for it, which no computer knows.
    pub untold: bool,
}

impl Place {
    /// The project of a workspace of `computer`'s list, by an id it has or
    /// had there.
    pub fn of(projects: &Projects, workspace: &str, terminal: u32, computer: &str) -> Option<Place> {
        let workspace = projects.find(workspace)?;
        let title = match computer {
            "local" => workspace.project.clone(),
            computer => format!("{} on {computer}", workspace.project),
        };
        Some(Place { terminal, workspace: workspace.id.clone(), title, untold: projects.untold() })
    }
}

/// What the window is to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    /// Put away: the files' tree again.
    Close,
    /// A file at a line, in a tab.
    Open(String, usize),
    /// In the person's editor.
    Editor(String, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Words,
    Case,
    Word,
    Regex,
    With,
    ReplaceAll,
    Files,
    Undo,
    Head(usize),
    Line(usize, usize),
    /// The Replace of one line, on it while the pointer is.
    ReplaceLine(usize, usize),
}

/// A row of the list: a file's head, or one of its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Head(usize),
    Line(usize, usize),
    /// What a file has past the lines it shows.
    More(usize),
}

/// Which field has the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Words,
    With,
    Files,
}

/// A Replace on its way, or what it did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replaced {
    pub replaced: usize,
    pub files: usize,
    pub tokens: Vec<String>,
    /// Files left as they were, with why.
    pub left: Vec<(String, String)>,
    /// An Undo, not a Replace: files put back.
    pub restored: Option<usize>,
}

/// The project a Replace is of: its files are put back there, whichever is
/// in front by then.
#[derive(Clone)]
struct Of {
    connection: Connection,
    workspace: String,
    title: String,
}

pub struct ProjectFind {
    pub place: Place,
    connection: Connection,
    words: TextField,
    with: TextField,
    files: TextField,
    focus: Focus,
    case: bool,
    word: bool,
    regex: bool,
    /// The last answer, kept while a newer one is asked.
    answer: Option<Answer>,
    /// What the answer was for: words, case, whole word, regex, files.
    answered: Option<Question>,
    failed: Option<String>,
    asking: Option<mpsc::Receiver<Result<String, String>>>,
    /// The newest question: older answers are dropped.
    newest: Arc<AtomicU64>,
    /// A Replace or its Undo on its way, and what the last one did; whether
    /// ⌘Z undoes it (nothing typed since).
    replacing: Option<(mpsc::Receiver<Result<Replaced, String>>, Of)>,
    replaced: Option<(Replaced, Of)>,
    undoes: bool,
    folded: HashSet<usize>,
    /// What a pattern's groups make of each match, made off the window's
    /// thread for the answer and the replacing words they are of; and which
    /// answer is in view (0.31).
    previews: Arc<std::sync::Mutex<Previews>>,
    answers: u64,
    /// The line with the keyboard: its file, and its place there.
    at: Option<(usize, usize)>,
    top: f64,
    hover: Option<Part>,
    held: Option<Part>,
    /// Whether it has the keys.
    pub keys: bool,
}

type Question = (String, bool, bool, bool, String);

impl ProjectFind {
    pub fn new(place: Place, connection: Connection) -> Self {
        ProjectFind {
            place,
            connection,
            words: TextField::default(),
            with: TextField::default(),
            files: TextField::default(),
            focus: Focus::Words,
            case: false,
            word: false,
            regex: false,
            answer: None,
            answered: None,
            failed: None,
            asking: None,
            newest: Arc::new(AtomicU64::new(0)),
            replacing: None,
            replaced: None,
            undoes: false,
            folded: HashSet::new(),
            previews: Arc::default(),
            answers: 0,
            at: None,
            top: 0.,
            hover: None,
            held: None,
            keys: true,
        }
    }

    /// Opened again: the words it had, chosen, to type over or go on with;
    /// in another project, the same words asked there.
    pub fn reopen(&mut self, view: View, place: Place, connection: Connection, chosen: Option<String>) {
        let moved = self.moved(place, connection);
        (self.keys, self.focus) = (true, Focus::Words);
        if let Some(words) = chosen.filter(|words| !words.trim().is_empty() && !words.contains('\n')) {
            self.words = TextField::new(words, true);
            self.ask(view);
            return;
        }
        self.words.select_all();
        if moved {
            self.ask(view);
        }
    }

    /// Goes along with the project in front, as Changes and Files beside it
    /// do: the same words are asked there. Whether it changed.
    pub fn go_to(&mut self, view: View, place: Place, connection: &Connection) -> bool {
        let moved = self.moved(place, connection.clone());
        if moved {
            self.ask(view);
        }
        moved
    }

    /// Takes the project in front, and lets go of what was found in another.
    /// Whether it is another.
    fn moved(&mut self, place: Place, connection: Connection) -> bool {
        let moved = place.workspace != self.place.workspace || !connection.same(&self.connection);
        (self.place, self.connection) = (place, connection);
        if moved {
            (self.answer, self.answered, self.undoes) = (None, None, false);
            (self.hover, self.held) = (None, None);
            self.folded.clear();
        }
        moved
    }

    /// The project in front, for a Replace in it.
    fn of(&self) -> Of {
        Of { connection: self.connection.clone(), workspace: self.place.workspace.clone(), title: self.place.title.clone() }
    }

    fn is_of(&self, of: &Of) -> bool {
        of.connection.same(&self.connection) && of.workspace == self.place.workspace
    }

    /// What the last Replace did, where the project it is of is in front.
    fn did(&self) -> Option<&Replaced> {
        self.replaced.as_ref().filter(|(_, of)| self.is_of(of)).map(|(done, _)| done)
    }

    /// Whether it looks on this computer.
    pub fn is_on(&self, connection: &Connection) -> bool {
        self.connection.same(connection)
    }

    /// The folder the paths found begin at.
    pub fn root(&self) -> Option<String> {
        self.answer.as_ref().map(|answer| answer.root.clone()).filter(|root| !root.is_empty())
    }

    /// Asks what was typed by then as soon as the project is told. Whether
    /// it was just now.
    pub fn follow(&mut self, view: View, projects: &Projects, connection: &Connection) -> bool {
        let told = self.told(projects, connection);
        if told {
            self.ask(view);
        }
        told
    }

    /// The project as its computer tells it now, with the one in front and
    /// its `projects`: opened before they were told, it goes by another id
    /// since. Whether that changed.
    fn told(&mut self, projects: &Projects, connection: &Connection) -> bool {
        if !Projects::stands_in(&self.place.workspace) || projects.untold() || !self.connection.same(connection) {
            return false;
        }
        let now = Place::of(projects, &self.place.workspace, self.place.terminal, connection.name());
        let now = now.unwrap_or_else(|| Place { untold: false, ..self.place.clone() });
        let changed = now != self.place;
        self.place = now;
        changed
    }

    /// Opened with these words, as with text chosen in a Terminal.
    pub fn with_words(mut self, view: View, words: Option<String>) -> Self {
        if let Some(words) = words.filter(|words| !words.trim().is_empty() && !words.contains('\n')) {
            self.words = TextField::new(words, true);
            self.ask(view);
        }
        self
    }

    fn field(&mut self) -> &mut TextField {
        match self.focus {
            Focus::Words => &mut self.words,
            Focus::With => &mut self.with,
            Focus::Files => &mut self.files,
        }
    }

    pub fn select_all(&mut self) {
        self.field().select_all();
    }

    /// No press on it is held: one that began on it ends there too.
    pub fn held_none(&self) -> bool {
        self.held.is_none() && !self.words.dragging && !self.with.dragging && !self.files.dragging
    }

    pub fn selected(&self) -> Option<&str> {
        match self.focus {
            Focus::Words => self.words.selected_text(),
            Focus::With => self.with.selected_text(),
            Focus::Files => self.files.selected_text(),
        }
    }

    /// What is asked now: words, case, whole word, regex, files.
    fn question(&self) -> Question {
        (self.words.value.clone(), self.case, self.word, self.regex, self.files.value.trim().to_owned())
    }

    /// The pattern the words make, where they are one; why not where they
    /// cannot be read.
    fn pattern(&self) -> Option<Result<Pattern, &'static str>> {
        (self.regex && !self.words.value.is_empty()).then(|| Pattern::new(&self.words.value, self.case))
    }

    /// The options of a search as `projects find` and `replace` take them.
    fn options(&self) -> Vec<String> {
        let (words, case, word, regex, files) = self.question();
        let mut args = vec![words];
        for (on, flag) in [(case, "--case"), (word, "--word"), (regex, "--regex")] {
            if on {
                args.push(flag.into());
            }
        }
        if !files.is_empty() {
            args.extend(["--files".into(), files]);
        }
        args
    }

    /// What its computer is asked now: nothing without words, nor with a
    /// pattern that cannot be read, nor while the project is still to be
    /// told.
    fn asks(&self) -> Option<Vec<String>> {
        if self.words.value.trim().is_empty() || self.pattern().is_some_and(|p| p.is_err()) || self.place.untold {
            return None;
        }
        let mut args = vec!["find".to_owned(), self.place.workspace.clone()];
        args.extend(self.options());
        Some(args)
    }

    /// Asks the project's computer again, a moment after typing rests; the
    /// answer to anything asked before is no longer wanted.
    fn ask(&mut self, view: View) {
        let mine = self.newest.fetch_add(1, Ordering::Relaxed) + 1;
        self.failed = None;
        (self.at, self.top) = (None, 0.);
        let Some(args) = self.asks() else {
            (self.asking, self.answer, self.answered) = (None, None, None);
            return;
        };
        let (tx, rx) = mpsc::channel();
        let (connection, waker, newest) = (self.connection.clone(), view.waker(), self.newest.clone());
        let asked = std::thread::Builder::new().name("find-in-files".into()).spawn(move || {
            std::thread::sleep(REST);
            if newest.load(Ordering::Relaxed) != mine {
                return;
            }
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let answer = super::projects::request(&connection, &args);
            if newest.load(Ordering::Relaxed) == mine && tx.send(answer).is_ok() {
                waker.wake();
            }
        });
        self.asking = asked.is_ok().then_some(rx);
    }

    /// Takes in what came: an answer, or what a Replace did. Whether it
    /// changed.
    pub fn wake(&mut self, view: View) -> bool {
        let mut changed = false;
        if let Some((replacing, of)) = &self.replacing {
            match replacing.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.replacing = None,
                Ok(done) => {
                    let of = of.clone();
                    self.replacing = None;
                    let here = self.is_of(&of);
                    if here {
                        // What the files hold now.
                        self.ask(view);
                    }
                    match done {
                        Ok(done) => {
                            self.undoes = here && done.restored.is_none() && !done.tokens.is_empty();
                            self.replaced = Some((done, of));
                        }
                        Err(why) if here => self.failed = Some(why),
                        Err(why) => self.failed = Some(format!("{}: {why}", of.title)),
                    }
                    changed = true;
                }
            }
        }
        let Some(asking) = &self.asking else { return changed };
        let answer = match asking.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return changed,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.asking = None;
                return changed;
            }
            Ok(answer) => answer,
        };
        self.asking = None;
        match answer.map(|text| Answer::read(&text)) {
            Ok(Some(answer)) => {
                self.answer = Some(answer);
                self.answered = Some(self.question());
                self.folded.clear();
                self.answers += 1;
                self.preview(view);
            }
            Ok(None) => self.failed = Some("The answer could not be read. Check the Moonship version on that computer.".into()),
            Err(why) if why == crate::projects::finding::STOPPED => {}
            Err(why) if why == crate::projects::UNKNOWN => self.failed = Some(older(&self.connection, "find in its projects")),
            Err(why) if why == crate::projects::finding::OLD_USAGE => self.failed = Some(older(&self.connection, "search by a regular expression")),
            Err(why) => self.failed = Some(why),
        }
        true
    }

    /// Whether the answer is of what is asked now, and so may be replaced.
    fn current(&self) -> bool {
        self.answer.is_some() && self.answered.as_ref() == Some(&self.question()) && self.asking.is_none()
    }

    /// Replaces in the files of the answer: all their matches, or those of
    /// one line. Off the window's thread, a batch of files at a time.
    fn replace(&mut self, view: View, only: Option<(usize, usize)>) {
        let Some(answer) = self.answer.as_ref().filter(|_| self.current() && self.replacing.is_none()) else { return };
        let files: Vec<(String, String, String)> = answer
            .files
            .iter()
            .enumerate()
            .filter(|(f, file)| !file.digest.is_empty() && only.is_none_or(|(of, _)| of == *f))
            .map(|(f, file)| {
                let lines = only.and_then(|(_, l)| answer.files[f].lines.get(l)).map(|line| line.number.to_string()).unwrap_or_default();
                (file.path.clone(), file.digest.clone(), lines)
            })
            .collect();
        if files.is_empty() {
            self.failed = Some(older(&self.connection, "replace in its files"));
            return;
        }
        let mut head = vec!["replace".to_owned(), self.place.workspace.clone()];
        head.extend(self.options());
        head.extend(["--with".to_owned(), self.with.value.clone(), "--".to_owned()]);
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let done = std::thread::Builder::new().name("replace-in-files".into()).spawn(move || {
            let _ = tx.send(replace_all(&connection, &head, &files));
            waker.wake();
        });
        self.replacing = done.is_ok().then_some((rx, self.of()));
        self.replaced = None;
        self.failed = None;
    }

    /// Puts back the files the last Replace changed.
    fn undo(&mut self, view: View) {
        let Some(replaced) = self.did().filter(|r| r.restored.is_none() && !r.tokens.is_empty() && self.replacing.is_none()) else { return };
        let (tokens, workspace) = (replaced.tokens.clone(), self.place.workspace.clone());
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let done = std::thread::Builder::new().name("replace-undo".into()).spawn(move || {
            let mut back = Replaced { restored: Some(0), ..Replaced::default() };
            for token in &tokens {
                match super::projects::request(&connection, &["replace-undo", &workspace, token]) {
                    Ok(text) => {
                        let Some(j) = J::parse(&text) else { continue };
                        *back.restored.get_or_insert(0) += j.num("restored").map_or(0, |n| n.max(0.) as usize);
                        back.left.extend(left_of(&j));
                    }
                    Err(why) => {
                        let _ = tx.send(Err(why));
                        waker.wake();
                        return;
                    }
                }
            }
            let _ = tx.send(Ok(back));
            waker.wake();
        });
        self.replacing = done.is_ok().then_some((rx, self.of()));
        self.undoes = false;
    }

    /// The rows of the list, as the answer and the folds have them.
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let Some(answer) = &self.answer else { return rows };
        for (f, file) in answer.files.iter().enumerate() {
            rows.push(Row::Head(f));
            if self.folded.contains(&f) {
                continue;
            }
            rows.extend((0..file.lines.len()).map(|l| Row::Line(f, l)));
            if file.more > 0 {
                rows.push(Row::More(f));
            }
        }
        rows
    }

    fn line_of(&self, f: usize, l: usize) -> Option<(&Found, &Line)> {
        let file = self.answer.as_ref()?.files.get(f)?;
        Some((file, file.lines.get(l)?))
    }

    /// The line with the keyboard: the one chosen, or the first.
    fn chosen(&self, rows: &[Row]) -> Option<(usize, usize)> {
        let lines = || rows.iter().filter_map(|row| if let Row::Line(f, l) = row { Some((*f, *l)) } else { None });
        lines().find(|at| Some(*at) == self.at).or_else(|| lines().next())
    }

    /// Where its parts lie in the panel's room `area`.
    fn form(&self, area: Rect, scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let pad = px(12.);
        let inner = (area.width - 2 * pad).max(0);
        let x = area.x + pad;
        let words = Rect { x, y: area.y, width: inner, height: px(FIELD) };
        // The switches, named, in a row or two as the room has them.
        let mut switches = Vec::new();
        let (mut sx, mut sy) = (x, words.y + words.height + px(8.));
        for (part, words_) in SWITCHES {
            let width = (Style::Message.wide(words_) * scale).ceil() as i32 + px(14.);
            if sx + width > x + inner && sx > x {
                (sx, sy) = (x, sy + px(SWITCH) + px(6.));
            }
            switches.push((part, Rect { x: sx, y: sy, width, height: px(SWITCH) }));
            sx += width + px(6.);
        }
        let mut y = sy + px(SWITCH) + px(8.);
        let invalid = self.pattern().is_some_and(|p| p.is_err());
        let problem = invalid.then(|| {
            let r = Rect { x, y, width: inner, height: px(18.) };
            y += px(20.);
            r
        });
        let all = match self.answer.as_ref().filter(|_| self.current()).map_or(0, |a| a.matches) {
            0 => "Replace All".to_owned(),
            matches => format!("Replace All {}", thousands(matches)),
        };
        let button_w = the::button_wide(&all, false, scale);
        let with = Rect { x, y, width: (inner - button_w - px(6.)).max(0), height: px(FIELD) };
        let replace_all = Rect { x: with.x + with.width + px(6.), y, width: button_w, height: px(FIELD) };
        let files = Rect { x, y: with.y + with.height + px(8.), width: inner, height: px(FIELD) };
        // What is said under the fields, on as many rows as it needs,
        // beside the Undo of the last Replace.
        let room = inner - self.undo_wide(scale).map_or(0, |w| w + px(6.));
        let said = super::talk::text::wrap_words(&self.status().0, Style::Entry, f64::from(room).max(40.) / scale);
        let status = Rect { x, y: files.y + files.height, width: inner, height: px(STATUS) + px(SAID) * (said.len() as i32 - 1).max(0) };
        let list = Rect { x: area.x, y: status.y + status.height, width: area.width, height: (area.y + area.height - status.y - status.height).max(0) };
        // Every line's number has the room the longest of them takes.
        let longest = self.answer.iter().flat_map(|a| &a.files).flat_map(|file| &file.lines).map(|line| line.number).max().unwrap_or_default();
        let numbers = px(18.).max((Style::Code.wide(&longest.to_string()) * scale).ceil() as i32);
        let rows = self.rows();
        let mut y = list.y;
        let mut laid = Vec::with_capacity(rows.len());
        for row in rows {
            let height = px(if matches!(row, Row::Head(_)) { HEAD } else { ROW });
            laid.push((row, Rect { x: area.x + px(6.), y, width: area.width - px(12.), height }));
            y += height;
        }
        let total = y - list.y;
        let most = (total + px(6.) - list.height).max(0);
        let scrolled = px(self.top).clamp(0, most);
        for (_, rect) in &mut laid {
            rect.y -= scrolled;
        }
        Form { area, words, switches, problem, with, replace_all, all, files, status, said, list, numbers, rows: laid, scrolled, most }
    }

    fn at(&self, form: &Form, x: f64, y: f64, scale: f64) -> Option<Part> {
        if let Some((part, _)) = form.switches.iter().find(|(_, r)| r.contains(x, y)) {
            return Some(*part);
        }
        for (part, r) in [(Part::Words, form.words), (Part::With, form.with), (Part::ReplaceAll, form.replace_all), (Part::Files, form.files)] {
            if r.contains(x, y) {
                return Some(part);
            }
        }
        if self.undo_at(form, scale).is_some_and(|r| r.contains(x, y)) {
            return Some(Part::Undo);
        }
        if !form.list.contains(x, y) {
            return None;
        }
        form.rows.iter().find(|(_, r)| r.contains(x, y)).and_then(|(row, r)| match row {
            Row::Head(f) => Some(Part::Head(*f)),
            Row::Line(f, l) if Self::one_at(*r, scale).contains(x, y) => Some(Part::ReplaceLine(*f, *l)),
            Row::Line(f, l) => Some(Part::Line(*f, *l)),
            Row::More(_) => None,
        })
    }

    /// The Replace of one line, at its right end.
    fn one_at(r: Rect, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        let w = (Style::Message.wide("Replace") * scale).ceil() as i32 + px(14.);
        Rect { x: r.x + r.width - w - px(4.), y: r.y + px(2.), width: w, height: r.height - px(4.) }
    }

    /// Where a line's words are in its row: after its number, and before its
    /// Replace while that shows.
    fn line_at(form: &Form, r: Rect, one: bool, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        let x = r.x + px(6.) + form.numbers + px(8.);
        let end = if one { Self::one_at(r, scale).x - px(4.) } else { r.x + r.width - px(6.) };
        Rect { x, width: (end - x).max(0), ..r }
    }

    /// Whether what was found can be replaced now.
    fn can_replace(&self) -> bool {
        self.current() && self.replacing.is_none() && self.answer.as_ref().is_some_and(|answer| answer.matches > 0)
    }

    /// What a row with no room for all it says tells in a tip: a file its
    /// name, and under it its folder; a line the whole of it.
    pub fn tip(&self, area: Rect, scale: f64, x: f64, y: f64) -> Option<String> {
        let form = self.form(area, scale);
        let &(row, r) = form.rows.iter().find(|(_, r)| form.list.contains(x, y) && r.contains(x, y))?;
        match row {
            Row::Head(f) => {
                let file = self.answer.as_ref()?.files.get(f)?;
                let head = Head::of(file, r, scale);
                let cut = |words: &str, style: Style, room: Rect| (style.wide(words) * scale).ceil() as i32 > room.width;
                let whole = !cut(head.called, Style::Heading, head.name) && !cut(head.within, Style::Note, head.folder);
                (!whole).then(|| if head.within.is_empty() { head.called.to_owned() } else { format!("{}\n{}", head.called, head.within) })
            }
            Row::Line(f, l) => {
                let (_, line) = self.line_of(f, l)?;
                let room = f64::from(Self::line_at(&form, r, self.can_replace(), scale).width) / scale;
                (Style::Mono.wide(&line.text) > room).then(|| broken(&line.text, TIP))
            }
            Row::More(_) => None,
        }
    }

    /// Where the Undo of the last Replace is, in the status line.
    fn undo_at(&self, form: &Form, scale: f64) -> Option<Rect> {
        let w = self.undo_wide(scale)?;
        Some(Rect { x: form.status.x + form.status.width - w, width: w, ..form.status })
    }

    /// How wide that Undo is, while there is one.
    fn undo_wide(&self, scale: f64) -> Option<i32> {
        self.did().filter(|r| r.restored.is_none() && !r.tokens.is_empty())?;
        Some((Style::Heading.wide("Undo") * scale).ceil() as i32 + (12. * scale).round() as i32)
    }

    /// Scrolls the line with the keyboard into sight.
    fn reveal(&mut self, area: Rect, scale: f64) {
        let form = self.form(area, scale);
        let rows: Vec<Row> = form.rows.iter().map(|(row, _)| *row).collect();
        let Some((f, l)) = self.chosen(&rows) else { return };
        let Some(i) = rows.iter().position(|row| *row == Row::Line(f, l)) else { return };
        let from = if l == 0 && i > 0 { i - 1 } else { i };
        let (top, bottom) = (form.rows[from].1.y, form.rows[i].1.y + form.rows[i].1.height);
        let (view_top, view_bottom) = (form.list.y, form.list.y + form.list.height);
        let by = if top < view_top { top - view_top } else if bottom > view_bottom { bottom - view_bottom } else { 0 };
        self.top = f64::from((form.scrolled + by).clamp(0, form.most)) / scale;
    }

    fn opened(&self, f: usize, l: usize, editor: bool) -> Outcome {
        match self.line_of(f, l) {
            Some((file, line)) if editor => Outcome::Editor(file.path.clone(), line.number),
            Some((file, line)) => Outcome::Open(file.path.clone(), line.number),
            None => Outcome::Stay,
        }
    }

    pub fn input(&mut self, view: View, event: &Event, area: Rect, scale: f64) -> Outcome {
        let form = self.form(area, scale);
        let before = self.question();
        let outcome = match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(view, key, &form, scale),
            Event::Text(text) | Event::Paste(text) => {
                let pasted = matches!(event, Event::Paste(_));
                let field = self.field();
                field.clear_composing();
                // One line: what comes after a line's end is not looked for.
                let text = text.lines().next().unwrap_or_default();
                field.insert(text, pasted);
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                let field = self.field();
                field.composing.clone_from(text);
                field.composing_cursor = *selected;
                Outcome::Stay
            }
            Event::Scroll(scroll) if form.area.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                self.top = (self.top - by).clamp(0., f64::from(form.most) / scale);
                self.hover = None;
                Outcome::Stay
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                Outcome::Stay
            }
            Event::Mouse(mouse) => self.mouse(view, mouse, &form, scale),
            _ => Outcome::Stay,
        };
        if self.question() != before {
            // Another search: what the last Replace did is said no more.
            self.undoes = false;
            self.replaced = None;
            self.ask(view);
        }
        if matches!(event, Event::Key(key) if key.kind == Some(KeyKind::Down)) {
            self.reveal(area, scale);
        }
        self.preview(view);
        outcome
    }

    /// Has what a pattern's groups make of each match made, off the
    /// window's thread, where the words are a pattern and something
    /// replaces them, unless it is made for this answer and these words.
    fn preview(&mut self, view: View) {
        let (Some(Ok(pattern)), Some(answer)) = (self.pattern(), self.answer.as_ref()) else { return };
        if self.with.value.is_empty() {
            return;
        }
        let key = (self.answers, self.with.value.clone(), self.words.value.clone(), self.case);
        {
            let mut previews = self.previews.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if previews.key.as_ref() == Some(&key) {
                return;
            }
            (previews.key, previews.rows) = (Some(key.clone()), Default::default());
        }
        let (files, with, previews, waker) = (answer.files.clone(), self.with.value.clone(), self.previews.clone(), view.waker());
        let _ = std::thread::Builder::new().name("find-previews".into()).spawn(move || {
            let rows = made(&files, &pattern, &with);
            let mut held = previews.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            // Only for what is still asked.
            if held.key.as_ref() == Some(&key) {
                held.rows = rows;
                drop(held);
                waker.wake();
            }
        });
    }

    /// What replaces the matches of line `l` of file `f`, as shown.
    fn shows<'a>(&'a self, replacing: bool, previews: &'a Previews, f: usize, l: usize) -> Shows<'a> {
        if !replacing {
            return Shows::Nothing;
        }
        if !self.regex {
            return Shows::Each(&self.with.value);
        }
        match previews.rows.get(&(f, l)) {
            Some(Some(words)) => Shows::Made(words),
            Some(None) => Shows::Slow,
            None => Shows::Waiting,
        }
    }

    fn key(&mut self, view: View, key: &window::Key, form: &Form, scale: f64) -> Outcome {
        let rows: Vec<Row> = form.rows.iter().map(|(row, _)| *row).collect();
        let lines: Vec<(usize, usize)> = rows.iter().filter_map(|row| if let Row::Line(f, l) = row { Some((*f, *l)) } else { None }).collect();
        let chosen = self.chosen(&rows);
        let place = chosen.and_then(|at| lines.iter().position(|line| *line == at)).unwrap_or(0);
        let page = ((f64::from(form.list.height) / (ROW * scale)) as usize).max(1);
        if key.composing {
            self.field().edit_key(view, key);
            return Outcome::Stay;
        }
        // ⌘Z just after a Replace puts the files back.
        let primary = key.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0;
        if primary && key.base.eq_ignore_ascii_case("z") && key.modifiers & modifiers::SHIFT == 0 && self.undoes {
            self.undo(view);
            return Outcome::Stay;
        }
        // What the key means here, as the table of each place's keys says:
        // ⌥⌘C and ⌥⌘W as VS Code has them.
        match place_keys::place("find-in-project").and_then(|here| here.act(key, |_| true)) {
            Some("close") => return Outcome::Close,
            // Tab goes from the words to what replaces them, to the files.
            Some("files") => {
                let back = key.modifiers & modifiers::SHIFT != 0;
                self.focus = match (self.focus, back) {
                    (Focus::Words, false) | (Focus::Files, true) => Focus::With,
                    (Focus::With, false) | (Focus::Words, true) => Focus::Files,
                    (Focus::Files, false) | (Focus::With, true) => Focus::Words,
                };
                return Outcome::Stay;
            }
            Some("open" | "editor") if self.focus == Focus::With && primary => {
                self.replace(view, None);
                return Outcome::Stay;
            }
            Some(act @ ("open" | "editor")) => {
                return match chosen.filter(|_| !key.repeat) {
                    Some((f, l)) => self.opened(f, l, act == "editor"),
                    None => Outcome::Stay,
                };
            }
            Some("step") => {
                let to = if key.code == 0x7e { place.saturating_sub(1) } else { (place + 1).min(lines.len().saturating_sub(1)) };
                self.at = lines.get(to).copied();
                return Outcome::Stay;
            }
            Some("page") => {
                let to = if key.code == 0x74 { place.saturating_sub(page) } else { (place + page).min(lines.len().saturating_sub(1)) };
                self.at = lines.get(to).copied();
                return Outcome::Stay;
            }
            Some("case") => {
                self.case = !self.case;
                return Outcome::Stay;
            }
            Some("word") => {
                self.word = !self.word;
                return Outcome::Stay;
            }
            _ => {}
        }
        if self.field().edit_key(view, key) {
            self.undoes = false;
        }
        Outcome::Stay
    }

    fn text_of(form: &Form, part: Focus, scale: f64) -> Rect {
        let lead = |n: f64| (n * scale).round() as i32;
        match part {
            Focus::Words => Rect { x: form.words.x + lead(30.), width: form.words.width - lead(36.), ..form.words },
            Focus::With => Rect { x: form.with.x + lead(10.), width: form.with.width - lead(16.), ..form.with },
            Focus::Files => Rect { x: form.files.x + lead(10.), width: form.files.width - lead(16.), ..form.files },
        }
    }

    fn mouse(&mut self, view: View, mouse: &window::Mouse, form: &Form, scale: f64) -> Outcome {
        let part = self.at(form, mouse.x, mouse.y, scale);
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(Self::pointer_for(part));
                // On a line, its Replace shows.
                self.hover = match part {
                    Some(Part::Line(f, l)) => Some(Part::Line(f, l)),
                    other => other,
                };
            }
            MouseKind::Down if mouse.button == 0 => {
                self.keys = true;
                let shift = mouse.modifiers & modifiers::SHIFT != 0;
                let field = match part {
                    Some(Part::Words) => Some(Focus::Words),
                    Some(Part::With) => Some(Focus::With),
                    Some(Part::Files) => Some(Focus::Files),
                    _ => None,
                };
                match field {
                    Some(focus) => {
                        self.focus = focus;
                        let r = Self::text_of(form, focus, scale);
                        let field = self.field();
                        field.locate_in(Style::Entry, mouse.x, r, scale, shift, mouse.clicks);
                        field.dragging = true;
                    }
                    None => self.held = part,
                }
            }
            MouseKind::Dragged => {
                let (focus, dragging) = (self.focus, self.field().dragging);
                if dragging {
                    let r = Self::text_of(form, focus, scale);
                    self.field().locate_in(Style::Entry, mouse.x, r, scale, true, 1);
                }
            }
            MouseKind::Up if mouse.button == 0 => {
                (self.words.dragging, self.with.dragging, self.files.dragging) = (false, false, false);
                if let Some(held) = self.held.take().filter(|held| Some(*held) == part) {
                    let editor = mouse.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && mouse.modifiers & modifiers::CONTROL != 0;
                    return self.press(view, held, editor);
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn press(&mut self, view: View, part: Part, command: bool) -> Outcome {
        match part {
            Part::Case => self.case = !self.case,
            Part::Word => self.word = !self.word,
            Part::Regex => self.regex = !self.regex,
            Part::ReplaceAll => self.replace(view, None),
            Part::ReplaceLine(f, l) => self.replace(view, Some((f, l))),
            Part::Undo => self.undo(view),
            Part::Head(f) => {
                if !self.folded.remove(&f) {
                    self.folded.insert(f);
                }
            }
            Part::Line(f, l) => {
                self.at = Some((f, l));
                return self.opened(f, l, command);
            }
            Part::Words | Part::With | Part::Files => {}
        }
        Outcome::Stay
    }

    fn pointer_for(part: Option<Part>) -> Pointer {
        match part {
            Some(Part::Words | Part::With | Part::Files) => Pointer::Text,
            Some(_) => Pointer::Link,
            None => Pointer::Arrow,
        }
    }

    pub fn pointer(&self, area: Rect, scale: f64, x: f64, y: f64) -> Pointer {
        Self::pointer_for(self.at(&self.form(area, scale), x, y, scale))
    }

    /// The line under the fields: what is being done, or what was found,
    /// or what the last Replace did.
    fn status(&self) -> (String, bool) {
        if let Some(why) = &self.failed {
            return (why.clone(), true);
        }
        if self.replacing.is_some() {
            return ("Replacing…".into(), false);
        }
        if let Some(done) = self.did() {
            return (replaced_words(done), false);
        }
        if self.words.value.trim().is_empty() {
            return ("Type to search in the project’s files.".into(), false);
        }
        if self.pattern().is_some_and(|p| p.is_err()) {
            return (String::new(), false);
        }
        match &self.answer {
            Some(answer) if self.current() || self.asking.is_none() => (said(answer, !self.files.value.trim().is_empty()), false),
            _ => ("Searching…".into(), false),
        }
    }

    /// The files field, while it is not typed in: what it reads, in words.
    fn files_summary(&self) -> String {
        let patterns: Vec<&str> = self.files.value.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
        if patterns.is_empty() {
            return String::new();
        }
        let named: Vec<&str> = patterns.iter().filter(|p| !p.starts_with('!')).copied().collect();
        let out: Vec<String> = patterns.iter().filter_map(|p| p.strip_prefix('!')).map(|p| format!("not {p}")).collect();
        let mut words = vec![if named.is_empty() { "all".to_owned() } else { named.join(", ") }];
        words.extend(out);
        format!("Files: {}", words.join(" · "))
    }

    /// `keys` is whether what is typed goes to it now. Gives back where the
    /// caret is.
    pub fn draw(&self, area: Rect, scale: f64, theme: &Theme, keys: bool, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let c = &theme.chrome;
        let form = self.form(area, scale);
        let mut p = Paint { marks, scale };
        // The words.
        let text = the::search(&mut p, form.words, "Find in files", !self.words.value.is_empty() || keys && self.focus == Focus::Words, "", State::REST.focused(keys && self.focus == Focus::Words), theme);
        let caret_words = self.words.paint_in(Style::Entry, &mut p, theme, Rect { width: text.width, ..text }, keys && self.focus == Focus::Words, "Find in files");
        // The switches, each with its name.
        for (part, words) in SWITCHES {
            let Some((_, r)) = form.switches.iter().find(|(of, _)| *of == part) else { continue };
            let on = match part {
                Part::Case => self.case,
                Part::Word => self.word,
                _ => self.regex,
            };
            let over = self.hover == Some(part);
            p.fill(*r, scale::HIGHLIGHT, if on { tint(c.chosen, 0xff) } else { c.tile });
            p.text(*r, words, Style::Message, Align::Center, if on || over { c.label } else { c.secondary });
        }
        if let Some(r) = form.problem {
            p.text(r, pattern::INVALID, Style::Note, Align::Start, theme.status_label("error"));
        }
        // What replaces the words, and Replace All.
        the::field(&mut p, form.with, State::REST.focused(keys && self.focus == Focus::With), theme);
        let caret_with = self.with.paint_in(Style::Entry, &mut p, theme, Self::text_of(&form, Focus::With, scale), keys && self.focus == Focus::With, "Replace");
        let can = self.can_replace();
        the::button(&mut p, form.replace_all, &form.all, None, Kind::Plain, State::hover(self.hover == Some(Part::ReplaceAll)).off(!can), theme);
        // The files read.
        the::field(&mut p, form.files, State::REST.focused(keys && self.focus == Focus::Files), theme);
        let summary = self.files_summary();
        let typing_files = keys && self.focus == Focus::Files;
        let caret_files = if typing_files || summary.is_empty() {
            self.files.paint_in(Style::Entry, &mut p, theme, Self::text_of(&form, Focus::Files, scale), typing_files, "Files: all · as src/** or !tests")
        } else {
            p.text(Self::text_of(&form, Focus::Files, scale), &summary, Style::Entry, Align::Start, c.label);
            None
        };
        let (_, bad) = self.status();
        let undo = self.undo_at(&form, scale);
        let status_r = undo.map_or(form.status, |u| Rect { width: u.x - form.status.x - p.px(6.), ..form.status });
        let step = p.px(SAID);
        let top = status_r.y + (status_r.height - form.said.len() as i32 * step) / 2;
        for (n, row) in form.said.iter().enumerate() {
            p.text(Rect { y: top + n as i32 * step, height: step, ..status_r }, row, Style::Entry, Align::Start, if bad { theme.status_label("error") } else { c.secondary });
        }
        if let Some(u) = undo {
            p.text(u, "Undo", Style::Heading, Align::Center, the::link_ink(theme));
        }
        if form.scrolled > 0 {
            p.fill(Rect { y: form.list.y - p.px(1.), height: p.px(1.), ..form.list }, 0., theme.edge());
        }
        p.marks.push(Mark::Clip(Some(form.list)));
        let chosen = self.chosen(&form.rows.iter().map(|(row, _)| *row).collect::<Vec<_>>());
        let answer = self.answer.as_ref();
        let stale = !self.current();
        let with = &self.with.value;
        let replacing = !with.is_empty() || self.focus == Focus::With && keys;
        let previews = self.previews.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (row, r) in &form.rows {
            if r.y + r.height < form.list.y || r.y > form.list.y + form.list.height {
                continue;
            }
            match *row {
                Row::Head(f) => {
                    let Some(file) = answer.and_then(|answer| answer.files.get(f)) else { continue };
                    if self.hover == Some(Part::Head(f)) {
                        p.fill(*r, scale::HIGHLIGHT, theme.over());
                    }
                    let fold = if self.folded.contains(&f) { Icon::Right } else { Icon::Down };
                    p.sized(Rect { x: r.x + p.px(1.), width: p.px(14.), ..*r }, fold, 11., c.secondary);
                    p.icon(Rect { x: r.x + p.px(20.), width: p.px(16.), ..*r }, Icon::File, c.secondary);
                    let head = Head::of(file, *r, scale);
                    p.text(head.name, head.called, Style::Heading, Align::Start, c.label);
                    p.text(head.folder, head.within, Style::Note, Align::Start, c.tertiary);
                    p.fill(head.pill, 8., c.tile);
                    p.text(head.pill, &head.count, Style::Count, Align::Center, c.secondary);
                }
                Row::Line(f, l) => {
                    let Some((_, line)) = self.line_of(f, l) else { continue };
                    let over = matches!(self.hover, Some(Part::Line(hf, hl) | Part::ReplaceLine(hf, hl)) if (hf, hl) == (f, l));
                    if chosen == Some((f, l)) && keys {
                        p.fill(*r, scale::HIGHLIGHT, c.tile);
                    } else if over {
                        p.fill(*r, scale::HIGHLIGHT, theme.over());
                    }
                    p.text(Rect { x: r.x + p.px(6.), width: form.numbers, ..*r }, &line.number.to_string(), Style::Code, Align::End, c.tertiary);
                    let one = over && can;
                    let text = Self::line_at(&form, *r, one, scale);
                    let shows = self.shows(replacing, &previews, f, l);
                    // It stays where it is while its Replace comes and goes.
                    let from = begins(line, f64::from(Self::line_at(&form, *r, false, scale).width) / scale);
                    draw_line(&mut p, text, (line, from), shows, stale, theme);
                    if one {
                        let b = Self::one_at(*r, scale);
                        p.fill(b, scale::HIGHLIGHT, if self.hover == Some(Part::ReplaceLine(f, l)) { theme.over() } else { tint(c.label, 0x10) });
                        p.text(b, "Replace", Style::Message, Align::Center, c.label);
                    }
                }
                Row::More(f) => {
                    let Some(file) = answer.and_then(|answer| answer.files.get(f)) else { continue };
                    let words = format!("{} more {} in this file", file.more, if file.more == 1 { "line" } else { "lines" });
                    let x = r.x + p.px(6.) + form.numbers + p.px(8.);
                    p.text(Rect { x, width: r.x + r.width - p.px(6.) - x, ..*r }, &words, Style::Note, Align::Start, c.tertiary);
                }
            }
        }
        p.marks.push(Mark::Clip(None));
        if form.most > 0 {
            let track = form.list;
            let height = (track.height * track.height / (track.height + form.most)).max(p.px(24.));
            let y = track.y + (track.height - height) * form.scrolled / form.most;
            p.fill(Rect { x: form.area.x + form.area.width - p.px(5.), y, width: p.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
        }
        if !keys {
            return None;
        }
        match self.focus {
            Focus::Words => caret_words,
            Focus::With => caret_with,
            Focus::Files => caret_files,
        }
    }

    pub fn describe(&self, area: Rect, scale: f64) -> String {
        let form = self.form(area, scale);
        let focused = |f: Focus| if self.keys && self.focus == f { " focused" } else { "" };
        let mut out = format!("find-in-files panel {} {}\n", form.area, self.place.title);
        let _ = writeln!(out, "find-in-files words {}{} text {}", form.words, focused(Focus::Words), self.words.value);
        for (part, r) in &form.switches {
            let (name, on) = match part {
                Part::Case => ("case", self.case),
                Part::Word => ("word", self.word),
                _ => ("regex", self.regex),
            };
            let _ = writeln!(out, "find-in-files {name} {r}{}", if on { " on" } else { "" });
        }
        if let Some(r) = form.problem {
            let _ = writeln!(out, "find-in-files problem {r} {}", pattern::INVALID);
        }
        let _ = writeln!(out, "find-in-files with {}{} text {}", form.with, focused(Focus::With), self.with.value);
        let _ = writeln!(out, "find-in-files replace-all {} {}", form.replace_all, form.all);
        let _ = writeln!(out, "find-in-files files {}{} text {}", form.files, focused(Focus::Files), self.files.value);
        let (status, _) = self.status();
        let by = self.answer.as_ref().map_or("", |answer| answer.by.as_str());
        let _ = writeln!(out, "find-in-files status {} {status}{}", form.status, if by.is_empty() { String::new() } else { format!(" | {by}") });
        if let Some(u) = self.undo_at(&form, scale) {
            let _ = writeln!(out, "find-in-files undo {u}");
        }
        let rows: Vec<Row> = form.rows.iter().map(|(row, _)| *row).collect();
        let chosen = self.chosen(&rows);
        let seen = |r: &Rect| r.y >= form.list.y && r.y + r.height <= form.list.y + form.list.height;
        let replacing = !self.with.value.is_empty();
        let previews = self.previews.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (row, r) in form.rows.iter().filter(|(_, r)| seen(r)) {
            match *row {
                Row::Head(f) => {
                    if let Some(file) = self.answer.as_ref().and_then(|answer| answer.files.get(f)) {
                        let _ = writeln!(out, "find-in-files-file {} {r} {}{}", file.path, file.lines.len() + file.more, if self.folded.contains(&f) { " folded" } else { "" });
                    }
                }
                Row::Line(f, l) => {
                    if let Some((file, line)) = self.line_of(f, l) {
                        let marked: Vec<&str> = line.spots.iter().filter_map(|(at, end)| line.text.get(*at..*end)).collect();
                        let shows = self.shows(replacing, &previews, f, l);
                        let becomes = if replacing { format!(" → {}", previewed(line, shows)) } else { String::new() };
                        let _ = writeln!(out, "find-in-files-line {}:{} {r}{} {} | {}{becomes}", file.path, line.number, if chosen == Some((f, l)) { " chosen" } else { "" }, line.text, marked.join(" "));
                        let _ = writeln!(out, "find-in-files-replace {}:{} {}", file.path, line.number, Self::one_at(*r, scale));
                    }
                }
                Row::More(f) => {
                    if let Some(file) = self.answer.as_ref().and_then(|answer| answer.files.get(f)) {
                        let _ = writeln!(out, "find-in-files-more {} {r} {}", file.path, file.more);
                    }
                }
            }
        }
        out
    }
}

/// What a pattern's groups make of each match: of an answer, the words
/// replacing, the words found and their case; by line, none where the
/// pattern takes too long.
#[derive(Default)]
struct Previews {
    key: Option<(u64, String, String, bool)>,
    rows: std::collections::HashMap<(usize, usize), Option<Vec<String>>>,
}

/// The most steps a preview's pattern takes on one line.
const PREVIEW_STEPS: u64 = 2_000_000;

/// The three switches, by their names alone.
const SWITCHES: [(Part, &str); 3] = [(Part::Case, "Match case"), (Part::Word, "Whole word"), (Part::Regex, "Regular expression")];

struct Form {
    area: Rect,
    words: Rect,
    switches: Vec<(Part, Rect)>,
    /// Where a pattern that cannot be read is said.
    problem: Option<Rect>,
    with: Rect,
    replace_all: Rect,
    all: String,
    files: Rect,
    status: Rect,
    /// What the status says, in the rows it takes.
    said: Vec<String>,
    list: Rect,
    /// The room of the line numbers.
    numbers: i32,
    rows: Vec<(Row, Rect)>,
    scrolled: i32,
    most: i32,
}

/// What replaces the matches of a line, as the list shows it.
#[derive(Clone, Copy)]
enum Shows<'a> {
    Nothing,
    /// The same words for each match.
    Each(&'a str),
    /// Words made for each match by a pattern's groups, off the window's
    /// thread.
    Made(&'a [String]),
    /// Not made yet: the matches struck through, nothing after them.
    Waiting,
    /// The pattern took too long on the line.
    Slow,
}

impl Shows<'_> {
    fn new_words(self, spot: usize) -> Option<String> {
        match self {
            Shows::Each(with) => Some(with.to_owned()),
            Shows::Made(all) => all.get(spot).cloned(),
            _ => None,
        }
    }
}

/// A line as it will read once replaced; where it cannot be told, why.
fn previewed(line: &Line, shows: Shows<'_>) -> String {
    if let Shows::Slow = shows {
        return pattern::TOO_LONG.to_owned();
    }
    let mut out = String::new();
    let mut from = 0;
    for (n, &(at, end)) in line.spots.iter().enumerate() {
        out.push_str(line.text.get(from..at).unwrap_or_default());
        out.push_str(&shows.new_words(n).unwrap_or_else(|| line.text.get(at..end).unwrap_or_default().to_owned()));
        from = end;
    }
    out.push_str(line.text.get(from..).unwrap_or_default());
    out
}

/// For each line found, the words a pattern's groups make of each of its
/// matches; none for a line it takes too long on. Run off the window's
/// thread, every match in a number of steps.
fn made(answer: &[Found], pattern: &Pattern, with: &str) -> std::collections::HashMap<(usize, usize), Option<Vec<String>>> {
    let mut out = std::collections::HashMap::new();
    for (f, file) in answer.iter().enumerate() {
        for (l, line) in file.lines.iter().enumerate() {
            let words = pattern.within(&line.text, PREVIEW_STEPS).map(|all| {
                line.spots.iter().map(|&(at, end)| all.iter().find(|found| (found.start, found.end) == (at, end)).map_or_else(|| with.to_owned(), |found| pattern::expand(with, &line.text, found))).collect()
            });
            out.insert((f, l), words);
        }
    }
    out
}

/// How a file's row lies: its name, its folder beside it, and how many
/// matches it has at the end.
struct Head<'a> {
    called: &'a str,
    name: Rect,
    within: &'a str,
    folder: Rect,
    count: String,
    pill: Rect,
}

impl<'a> Head<'a> {
    fn of(file: &'a Found, r: Rect, scale: f64) -> Self {
        let px = |n: f64| (n * scale).round() as i32;
        let (within, called) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        let count = (file.lines.iter().map(|l| l.spots.len().max(1)).sum::<usize>() + file.more).to_string();
        let wide = (Style::Count.wide(&count) * scale).ceil() as i32 + px(12.);
        let pill = Rect { x: r.x + r.width - wide - px(6.), y: r.y + (r.height - px(16.)) / 2, width: wide, height: px(16.) };
        let (x, end) = (r.x + px(43.), pill.x - px(8.));
        let name = Rect { x, width: ((Style::Heading.wide(called) * scale).ceil() as i32).min(end - x).max(0), ..r };
        let at = name.x + name.width + px(7.);
        Self { called, name, within, folder: Rect { x: at, width: (end - at).max(0), ..r }, count, pill }
    }
}

/// How many characters a tip has in a row, of a line longer than that.
const TIP: usize = 80;

/// `text` in rows of so many characters at most, broken between its words
/// where that is possible.
fn broken(text: &str, most: usize) -> String {
    let mut rows = vec![];
    let mut rest = text.trim();
    while let Some((end, _)) = rest.char_indices().nth(most) {
        let at = rest[..end].rfind(' ').filter(|&at| at > 0).unwrap_or(end);
        rows.push(rest[..at].trim_end());
        rest = rest[at..].trim_start();
    }
    rows.push(rest);
    rows.join("\n")
}

/// From which byte its row shows a line, `room` points wide: from the
/// first, or from a little before the first words found where those would
/// be out of sight behind the row's end.
fn begins(line: &Line, room: f64) -> usize {
    let Some(&(at, end)) = line.spots.first() else { return 0 };
    let (Some(before), Some(found)) = (line.text.get(..at), line.text.get(at..end)) else { return 0 };
    let wide = |words: &str| Style::Mono.wide(words);
    if wide(before) + wide(found) <= room {
        return 0;
    }
    let lead = (room - wide(found)).clamp(0., room / 3.) - wide("…");
    let from = before.char_indices().rev().map(|(i, _)| i).take_while(|&i| wide(&before[i..]) <= lead).last().unwrap_or(at);
    from + before[from..].len() - before[from..].trim_start().len()
}

/// A line found, from a byte of it on: its words marked, and where something
/// replaces them, the words struck through with what replaces them after, in
/// green.
fn draw_line(p: &mut Paint<'_, '_>, r: Rect, (line, mut from): (&Line, usize), shows: Shows<'_>, stale: bool, theme: &Theme) {
    let c = &theme.chrome;
    let scale = p.scale;
    let wide = |words: &str| (Style::Mono.wide(words) * scale).round() as i32;
    let ink = if stale { c.secondary } else { c.label };
    let mark = if theme.is_dark() { [0xe8, 0xb3, 0x39] } else { [0xf2, 0xc9, 0x4c] };
    let marked = if theme.is_dark() && !stale { [0xf3, 0xd2, 0x8a] } else { ink };
    let added = c.status[3];
    let mut x = r.x;
    let end = r.x + r.width;
    // Where the pattern took too long, the row says so at its end.
    let end = if let Shows::Slow = shows {
        let w = (Style::Note.wide(pattern::TOO_LONG) * scale).ceil() as i32;
        p.text(Rect { x: end - w, width: w, ..r }, pattern::TOO_LONG, Style::Note, Align::End, c.tertiary);
        end - w - p.px(8.)
    } else {
        end
    };
    let piece = |p: &mut Paint<'_, '_>, words: &str, color, x: &mut i32| {
        if *x >= end || words.is_empty() {
            return;
        }
        let w = wide(words);
        p.text(Rect { x: *x, width: (end - *x).max(0), ..r }, words, Style::Mono, Align::Start, color);
        *x += w;
    };
    let struck = !matches!(shows, Shows::Nothing | Shows::Slow);
    if from > 0 {
        piece(p, "…", c.tertiary, &mut x);
    }
    for (n, &(at, stop)) in line.spots.iter().enumerate() {
        let (Some(before), Some(found)) = (line.text.get(from..at), line.text.get(at..stop)) else { continue };
        piece(p, before, ink, &mut x);
        if x >= end {
            break;
        }
        let w = wide(found).max(p.px(2.)).min(end - x);
        p.fill(Rect { x, y: r.y + p.px(3.), width: w, height: r.height - p.px(6.) }, 2., tint(mark, if theme.is_dark() { 0x55 } else { 0x88 }));
        let at_x = x;
        piece(p, found, marked, &mut x);
        if struck {
            p.fill(Rect { x: at_x, y: r.y + r.height / 2, width: (x - at_x).min(end - at_x), height: p.px(1.).max(1) }, 0., tint(ink, 0xd0));
            let new = shows.new_words(n).unwrap_or_default();
            if !new.is_empty() && x < end {
                let w = wide(&new).min(end - x);
                p.fill(Rect { x, y: r.y + p.px(3.), width: w, height: r.height - p.px(6.) }, 2., tint(added, 0x40));
                piece(p, &new, added, &mut x);
            }
        }
        from = stop;
    }
    if let Some(rest) = line.text.get(from..) {
        piece(p, rest, ink, &mut x);
    }
}

/// The files that left out, with why, from an answer of `replace`.
fn left_of(j: &J) -> Vec<(String, String)> {
    j.arr("left").iter().filter_map(|left| Some((left.str("path")?.to_owned(), left.str("why")?.to_owned()))).collect()
}

/// Replaces in `files`, a batch at a time: all that each batch did, or why
/// none could be.
fn replace_all(connection: &Connection, head: &[String], files: &[(String, String, String)]) -> Result<Replaced, String> {
    let mut done = Replaced::default();
    let mut batches: Vec<Vec<&(String, String, String)>> = vec![Vec::new()];
    let mut size = 0;
    for file in files {
        let weight = file.0.len() + file.1.len() + file.2.len() + 16;
        if size + weight > BATCH && batches.last().is_some_and(|b| !b.is_empty()) {
            batches.push(Vec::new());
            size = 0;
        }
        size += weight;
        if let Some(batch) = batches.last_mut() {
            batch.push(file);
        }
    }
    for batch in batches.into_iter().filter(|b| !b.is_empty()) {
        let mut args: Vec<&str> = head.iter().map(String::as_str).collect();
        for (path, digest, lines) in batch {
            args.extend([path.as_str(), digest.as_str(), lines.as_str()]);
        }
        match super::projects::request(connection, &args) {
            Ok(text) => {
                let Some(j) = J::parse(&text) else { return Err("The answer could not be read. Check the Moonship version on that computer.".into()) };
                done.replaced += j.num("replaced").map_or(0, |n| n.max(0.) as usize);
                done.files += j.num("files").map_or(0, |n| n.max(0.) as usize);
                if let Some(token) = j.str("token").filter(|t| !t.is_empty()) {
                    done.tokens.push(token.to_owned());
                }
                done.left.extend(left_of(&j));
            }
            Err(why) if why == crate::projects::UNKNOWN => return Err(older(connection, "replace in its files")),
            // A batch failed after others went: say what went, and why.
            Err(why) if done.files > 0 => {
                done.left.push((String::new(), why));
                break;
            }
            Err(why) => return Err(why),
        }
    }
    Ok(done)
}

/// What a Replace or its Undo did, in a line.
pub fn replaced_words(done: &Replaced) -> String {
    let plural = |n: usize, one: &str, many: &str| format!("{} {}", thousands(n), if n == 1 { one } else { many });
    let mut out = match done.restored {
        Some(n) => format!("Put back {}.", plural(n, "file", "files")),
        None if done.replaced == 0 => "Nothing was replaced.".to_owned(),
        None => format!("Replaced {} in {}.", plural(done.replaced, "match", "matches"), plural(done.files, "file", "files")),
    };
    let mut why: Vec<(&str, usize)> = Vec::new();
    for (_, reason) in &done.left {
        match why.iter_mut().find(|(r, _)| r == reason) {
            Some((_, n)) => *n += 1,
            None => why.push((reason, 1)),
        }
    }
    for (reason, n) in why {
        let _ = write!(out, " {} {reason}: left as {}.", plural(n, "file", "files"), if n == 1 { "it was" } else { "they were" });
    }
    out
}

/// What is said of an answer: how much, in how many files, and why less
/// than there is where it stopped.
pub fn said(answer: &Answer, pattern: bool) -> String {
    let files = answer.files.len();
    if answer.lines == 0 {
        return match (answer.complete, pattern) {
            (false, _) => format!("Nothing was found before the search stopped: {}. Narrow the words or the files.", answer.why),
            (true, true) => "No results in files of that pattern.".into(),
            (true, false) => "No results.".into(),
        };
    }
    let plural = |n: usize, one: &str, many: &str| format!("{} {}", thousands(n), if n == 1 { one } else { many });
    let found = format!("{} in {}", plural(answer.matches, "result", "results"), plural(files, "file", "files"));
    match answer.complete {
        true => found,
        false if answer.why == "more than 2,000 lines" => "Stopped after 2,000 results. Narrow the words or the files.".into(),
        false => format!("{found}. Stopped: {}. Narrow the words or the files.", answer.why),
    }
}

/// A count with its thousands apart: "2,403".
pub(super) fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// What is said where the project's computer has a Moonship from before
/// what is asked of it.
fn older(connection: &Connection, to: &str) -> String {
    match connection.name() {
        "local" => format!("Update Moonship on this computer to {to}."),
        name => format!("Update Moonship on {name} to {to}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_and_ranges_off_its_characters_are_left_out() {
        let text = r#"{"version":1,"root":"/p","by":"git grep","lines":2,"matches":3,"complete":true,"why":"","files":[{"path":"src/a.rs","more":0,"lines":[{"line":2,"text":"let needle = 1;","spots":[[4,10],[40,50],[5,3]]},{"line":0,"text":"x","spots":[]}]},{"path":"/etc/passwd","more":0,"lines":[]},{"path":"b.rs","more":4,"lines":[{"line":9,"text":"şneedle","spots":[[1,4],[2,8]]}]}]}"#;
        let answer = Answer::read(text).unwrap_or_default();
        assert_eq!(answer.files.len(), 2);
        assert_eq!(answer.files[0].lines, [Line { number: 2, text: "let needle = 1;".into(), spots: vec![(4, 10)] }]);
        assert_eq!(answer.files[1].more, 4);
        assert_eq!(answer.files[1].lines[0].spots, [(2, 8)]);
        assert_eq!((answer.root.as_str(), answer.lines, answer.matches, answer.complete), ("/p", 2, 3, true));
        assert_eq!(Answer::read("{}"), None);
        assert_eq!(Answer::read("not json"), None);
    }

    #[test]
    fn what_is_found_is_said_with_its_counts_and_why_it_stopped() {
        let file = Found { path: "a".into(), more: 0, lines: vec![Line::default()], digest: String::new() };
        let answer = Answer { files: vec![file.clone(), file], lines: 2, matches: 1234, complete: true, ..Answer::default() };
        assert_eq!(said(&answer, false), "1,234 results in 2 files");
        let cut = Answer { complete: false, why: "more than 2,000 lines".into(), ..answer.clone() };
        assert_eq!(said(&cut, false), "Stopped after 2,000 results. Narrow the words or the files.");
        assert_eq!(said(&Answer { complete: true, ..Answer::default() }, true), "No results in files of that pattern.");
        assert_eq!(said(&Answer { complete: true, ..Answer::default() }, false), "No results.");
    }

    #[test]
    fn its_switches_are_named_in_words_alone_and_replace_all_is_in_title_case() {
        let find = ProjectFind::new(Place { terminal: 1, workspace: "w".into(), title: "orbit".into(), untold: false }, Connection::default());
        let area = Rect { x: 0, y: 0, width: 608, height: 1600 };
        let form = find.form(area, 2.);
        let named: Vec<&str> = form.switches.iter().filter_map(|(part, _)| SWITCHES.iter().find(|(of, _)| of == part).map(|(_, words)| *words)).collect();
        assert_eq!(named, ["Match case", "Whole word", "Regular expression"]);
        assert_eq!(form.all, "Replace All");
        // Each in the panel, under the words and over what replaces them.
        for (_, r) in &form.switches {
            assert!(r.x >= area.x && r.x + r.width <= area.x + area.width && r.y > form.words.y && r.y + r.height < form.with.y, "{r}");
        }
    }

    #[test]
    fn a_project_still_to_be_told_is_asked_in_by_its_own_id_and_not_before() {
        let mut projects = Projects::default();
        projects.preview([(1, 1, "/Code/orbit/src".to_owned())].into_iter());
        let here = Connection::default();
        let mut find = ProjectFind::new(Place::of(&projects, "local-1", 1, "local").unwrap(), here.clone());
        find.words = TextField::new("needle".into(), false);
        // Until then it says that it looks: the id is the window's alone.
        assert!(!find.told(&projects, &here));
        assert_eq!((find.asks(), find.status()), (None, ("Searching…".into(), false)));
        assert!(!find.can_replace());
        // Told, its row is the project the folder is in; another computer's
        // projects say nothing of it.
        for ws in &mut projects.workspaces {
            (ws.id, ws.folder, ws.project) = ("a1".into(), "/Code/orbit".into(), "Orbit".into());
        }
        projects.ready = true;
        assert!(!find.told(&projects, &Connection::default()));
        assert!(find.told(&projects, &here));
        assert_eq!(find.place, Place { terminal: 1, workspace: "a1".into(), title: "Orbit".into(), untold: false });
        assert_eq!(find.asks().unwrap()[..3], ["find", "a1", "needle"]);
        assert!(!find.told(&projects, &here), "it is told once");
        assert_eq!(Place::of(&projects, "local-1", 1, "studio").unwrap().title, "Orbit on studio");
    }

    #[test]
    fn it_goes_along_with_the_project_in_front_and_a_replace_stays_with_its_own() {
        let place = |terminal, id: &str| Place { terminal, workspace: id.into(), title: id.into(), untold: false };
        let here = Connection::default();
        let mut find = ProjectFind::new(place(1, "orbit"), here.clone());
        find.words = TextField::new("needle".into(), false);
        let found = Answer { root: "/Code/orbit".into(), files: vec![Found { path: "a.rs".into(), digest: "d".repeat(64), ..Found::default() }], lines: 1, matches: 1, complete: true, ..Answer::default() };
        let answered = |find: &mut ProjectFind| (find.answer, find.answered) = (Some(found.clone()), Some(find.question()));
        answered(&mut find);
        find.replaced = Some((Replaced { replaced: 1, files: 1, tokens: vec!["t".into()], ..Replaced::default() }, find.of()));
        find.undoes = true;
        // Another tab of the same project: nothing is asked again.
        assert!(!find.moved(place(2, "orbit"), here.clone()));
        assert!(find.can_replace() && find.place.terminal == 2);
        assert_eq!((find.status().0.as_str(), find.undo_wide(2.).is_some()), ("Replaced 1 match in 1 file.", true));
        // Another project: what was found in the first is gone at once, so
        // that nothing is replaced or opened there, and its Undo with it.
        assert!(find.moved(place(3, "atlas"), here.clone()));
        assert!(!find.can_replace() && !find.undoes && find.root().is_none());
        assert_eq!((find.status().0.as_str(), find.undo_wide(2.)), ("Searching…", None));
        assert_eq!(find.asks().unwrap()[..3], ["find", "atlas", "needle"]);
        // Back in the first, what was replaced there can be undone.
        assert!(find.moved(place(1, "orbit"), here.clone()));
        assert!(find.undo_wide(2.).is_some());
        // The same workspace id on another computer is another project.
        assert!(find.moved(place(1, "orbit"), Connection::default()));
        assert!(find.undo_wide(2.).is_none());
    }

    #[test]
    fn a_project_its_computer_does_not_tell_is_asked_in_all_the_same() {
        // The list did not come: the computer says what is wrong, where the
        // panel would say for good that it looks.
        let mut projects = Projects::default();
        projects.preview([(1, 1, "/Code/orbit".to_owned())].into_iter());
        let here = Connection::default();
        let mut find = ProjectFind::new(Place::of(&projects, "local-1", 1, "local").unwrap(), here.clone());
        find.words = TextField::new("needle".into(), false);
        projects.error = Some("Cannot load projects right now.".into());
        assert!(find.told(&projects, &here));
        assert_eq!(find.asks().unwrap()[..2], ["find", "local-1"]);
        assert!(!find.told(&projects, &here));
        // It came later after all.
        (projects.error, projects.ready) = (None, true);
        projects.workspaces[0].id = "a1".into();
        assert!(find.told(&projects, &here));
        assert_eq!(find.asks().unwrap()[..2], ["find", "a1"]);
    }

    #[test]
    fn a_long_line_begins_a_little_before_its_words_and_a_cut_row_tells_all_in_a_tip() {
        let line = |text: &str| {
            let at = text.find("needle").unwrap();
            Line { number: 7, text: text.into(), spots: vec![(at, at + 6)] }
        };
        let room = Style::Mono.wide("a line of thirty characters, 0");
        // In sight as it is: from its first letter.
        for text in ["needle", "let needle = thread(eye);", "twenty-four characters, needle and more after it"] {
            assert_eq!(begins(&line(text), room), 0, "{text}");
        }
        // Behind the row's end: a little before the words, whole in sight,
        // never on a space.
        for text in ["let eye = haystack.iter().find(|straw| straw.needle).map(thread);", "…cut by its computer already, forty of it before the needle and so on…", "ğüşöçİ ğüşöçİ ğüşöçİ ğüşöçİ ğüşöçİ needle"] {
            let from = begins(&line(text), room);
            let (at, shown) = (text.find("needle").unwrap(), &text[from..]);
            assert!(from > 0 && from < at && !shown.starts_with(' '), "{shown}");
            assert!(Style::Mono.wide("…") + Style::Mono.wide(&text[from..at + 6]) <= room, "{shown}");
        }
        // Words longer than the row: from where they begin.
        let wide = Line { number: 1, text: format!("let x = {}", "n".repeat(90)), spots: vec![(8, 98)] };
        assert_eq!(begins(&wide, room), 8);
        // A tip only where the row does not say all.
        let mut find = ProjectFind::new(Place { terminal: 1, workspace: "w".into(), title: "orbit".into(), untold: false }, Connection::default());
        let area = Rect { x: 0, y: 0, width: 608, height: 1600 };
        let long = format!("let eye = haystack.iter().find(|straw| straw.needle){}", ".map(thread)".repeat(8));
        let file = |path: &str, lines| Found { path: path.into(), more: 0, lines, digest: String::new() };
        find.words = TextField::new("needle".into(), false);
        find.answer = Some(Answer {
            files: vec![file("src/eye.rs", vec![line("let needle = 1;"), line(&long)]), file("packages/a-folder-of-many-parts/src/main/kotlin/AbstractSingletonNeedleFactory.kt", vec![])],
            lines: 2,
            matches: 2,
            complete: true,
            ..Answer::default()
        });
        find.answered = Some(find.question());
        let tips: Vec<Option<String>> = find.form(area, 2.).rows.iter().map(|(_, r)| find.tip(area, 2., f64::from(r.x + 20), f64::from(r.y + 6))).collect();
        let [None, None, Some(whole), Some(named)] = &tips[..] else { panic!("{tips:?}") };
        assert!(whole.lines().count() > 1 && whole.lines().all(|row| row.chars().count() <= TIP), "{whole}");
        assert_eq!(whole.replace(['\n', ' '], ""), long.replace(' ', ""));
        assert_eq!(named, "AbstractSingletonNeedleFactory.kt\npackages/a-folder-of-many-parts/src/main/kotlin");
        assert_eq!(broken("one two three", 8), "one two\nthree");
    }

    #[test]
    fn what_was_found_has_the_room_it_needs_and_no_more() {
        let mut find = ProjectFind::new(Place { terminal: 1, workspace: "w".into(), title: "orbit".into(), untold: false }, Connection::default());
        let line = |number| Line { number, text: "let orbit = 1;".into(), spots: vec![(4, 9)] };
        let file = |number| Found { path: "src/orbit.rs".into(), more: 0, lines: vec![line(number)], digest: String::new() };
        let area = |points: i32| Rect { x: 0, y: 0, width: points * 2, height: 1600 };
        find.words = TextField::new("orbit".into(), false);
        find.answer = Some(Answer { files: vec![file(9)], lines: 1, matches: 2403, complete: true, ..Answer::default() });
        find.answered = Some(find.question());
        // One row says it, straight over the list, in the widest and in the
        // narrowest panel.
        for points in [304, 240] {
            let form = find.form(area(points), 2.);
            assert_eq!(form.all, "Replace All 2,403");
            assert_eq!((form.said.len(), form.status.height, form.list.y), (1, 60, form.status.y + 60), "{points}");
            assert!(form.replace_all.x + form.replace_all.width <= points * 2, "{points}");
        }
        // The numbers of a long file's lines are whole, and the lines of a
        // short one do not start further in for them.
        let short = find.form(area(304), 2.).numbers;
        if let Some(answer) = &mut find.answer {
            answer.files.push(file(90_001));
        }
        let long = find.form(area(304), 2.).numbers;
        assert_eq!(short, 36);
        assert!(long > short && f64::from(long) >= Style::Code.wide("90001") * 2., "{long}");
        // What a Replace left out needs more rows, each beside its Undo.
        find.replaced = Some((Replaced { replaced: 2, files: 1, tokens: vec!["t".into()], left: vec![("a".into(), "changed on disk since".into())], ..Replaced::default() }, find.of()));
        let form = find.form(area(240), 2.);
        let undo = find.undo_wide(2.).unwrap();
        assert!(form.said.len() > 1 && form.list.y == form.status.y + form.status.height);
        for row in &form.said {
            assert!((Style::Entry.wide(row) * 2.).floor() as i32 <= form.status.width - undo, "{row}");
        }
    }
}
