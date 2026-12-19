//! Find in Project (⇧⌘F): the lines of the project's files that hold the
//! words typed, by file, as they are typed. The project's computer reads
//! them (`moonship projects find`), off the window's thread: a newer search
//! takes the place of the one before, and the answer of an older one is
//! never shown. Return opens a line's file at it in a tab; ⌘Return in the
//! person's editor.
//!
//! As VS Code's search view (`workbench/contrib/search/browser`), T3 Code's
//! and Orca's: switches for case and whole words, a pattern of the files
//! to read, the matches counted with the files they are in, files that
//! fold, and the words marked in each line.
use super::{
    card::{Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    look::{self as the, State},
    place_keys,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::TextField,
    theme::{Theme, scale},
};
use crate::chat::js::J;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// Sizes, in points.
const WIDTH: f64 = 760.;
const TALL: f64 = 640.;
const TOP: f64 = 52.;
const FIELD: f64 = 34.;
const FILES: f64 = 30.;
const STATUS: f64 = 30.;
const HEAD: f64 = 30.;
const ROW: f64 = 26.;
const FOOT: f64 = 34.;
/// How long typing rests before the computer is asked.
const REST: Duration = Duration::from_millis(140);

/// What a computer found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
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
                Some(Found { path, more: file.num("more").map_or(0, |n| n.max(0.) as usize), lines })
            })
            .collect();
        Some(Answer { files, lines: count("lines")?, matches: count("matches")?, complete: j.flag("complete"), why: j.str("why").unwrap_or_default().to_owned(), by: j.str("by").unwrap_or_default().to_owned() })
    }
}

/// Where the card is looking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The Terminal whose project it is: files open through it.
    pub terminal: u32,
    pub workspace: String,
    /// The project's name, and its computer's where it is another's.
    pub title: String,
}

/// What the window is to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    /// A file at a line, in a tab.
    Open(String, usize),
    /// In the person's editor.
    Editor(String, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Close,
    Words,
    Case,
    Word,
    Files,
    Head(usize),
    Line(usize, usize),
}

/// A row of the list: a file's head, or one of its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Head(usize),
    Line(usize, usize),
    /// What a file has past the lines it shows.
    More(usize),
}

pub struct ProjectFind {
    pub place: Place,
    connection: Connection,
    words: TextField,
    files: TextField,
    /// The pattern of files has the keyboard.
    in_files: bool,
    case: bool,
    word: bool,
    /// The last answer, kept while a newer one is asked.
    answer: Option<Answer>,
    /// What the answer was for: words, case, whole word, files.
    answered: Option<(String, bool, bool, String)>,
    failed: Option<String>,
    asking: Option<mpsc::Receiver<Result<String, String>>>,
    /// The newest question: older answers are dropped.
    newest: Arc<AtomicU64>,
    folded: HashSet<usize>,
    /// The line with the keyboard: its file, and its place there.
    at: Option<(usize, usize)>,
    top: f64,
    hover: Option<Part>,
    held: Option<Part>,
    /// Shown, or put away with its words kept.
    pub open: bool,
}

impl ProjectFind {
    pub fn new(place: Place, connection: Connection) -> Self {
        ProjectFind {
            place,
            connection,
            words: TextField::default(),
            files: TextField::default(),
            in_files: false,
            case: false,
            word: false,
            answer: None,
            answered: None,
            failed: None,
            asking: None,
            newest: Arc::new(AtomicU64::new(0)),
            folded: HashSet::new(),
            at: None,
            top: 0.,
            hover: None,
            held: None,
            open: true,
        }
    }

    /// Opened again: the words it had, chosen, to type over or go on with;
    /// in another project, the same words asked there.
    pub fn reopen(&mut self, view: View, place: Place, connection: Connection, chosen: Option<String>) {
        let moved = place != self.place || !connection.same(&self.connection);
        (self.place, self.connection, self.open, self.in_files) = (place, connection, true, false);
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

    /// Opened with these words, as with text chosen in a Terminal.
    pub fn with_words(mut self, view: View, words: Option<String>) -> Self {
        if let Some(words) = words.filter(|words| !words.trim().is_empty() && !words.contains('\n')) {
            self.words = TextField::new(words, true);
            self.ask(view);
        }
        self
    }

    pub fn select_all(&mut self) {
        if self.in_files { self.files.select_all() } else { self.words.select_all() }
    }

    pub fn selected(&self) -> Option<&str> {
        if self.in_files { self.files.selected_text() } else { self.words.selected_text() }
    }

    /// What is asked now: words, case, whole word, files.
    fn question(&self) -> (String, bool, bool, String) {
        (self.words.value.clone(), self.case, self.word, self.files.value.trim().to_owned())
    }

    /// Asks the project's computer again, a moment after typing rests; the
    /// answer to anything asked before is no longer wanted.
    fn ask(&mut self, view: View) {
        let mine = self.newest.fetch_add(1, Ordering::Relaxed) + 1;
        self.failed = None;
        (self.at, self.top) = (None, 0.);
        let (words, case, word, files) = self.question();
        if words.trim().is_empty() {
            (self.asking, self.answer, self.answered) = (None, None, None);
            return;
        }
        let mut args = vec!["find".to_owned(), self.place.workspace.clone(), words];
        if case {
            args.push("--case".into());
        }
        if word {
            args.push("--word".into());
        }
        if !files.is_empty() {
            args.extend(["--files".into(), files]);
        }
        let (tx, rx) = mpsc::channel();
        let (connection, waker, newest) = (self.connection.clone(), view.waker(), self.newest.clone());
        let asked = std::thread::Builder::new().name("find-in-project".into()).spawn(move || {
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

    /// Takes in an answer that came: whether the card changed.
    pub fn wake(&mut self) -> bool {
        let Some(asking) = &self.asking else { return false };
        let answer = match asking.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.asking = None;
                return false;
            }
            Ok(answer) => answer,
        };
        self.asking = None;
        match answer.map(|text| Answer::read(&text)) {
            Ok(Some(answer)) => {
                self.answer = Some(answer);
                self.answered = Some(self.question());
                self.folded.clear();
            }
            Ok(None) => self.failed = Some("The answer could not be read. Check the Moonship version on that computer.".into()),
            Err(why) if why == crate::projects::finding::STOPPED => {}
            Err(why) if why == crate::projects::UNKNOWN => self.failed = Some(older(&self.connection)),
            Err(why) => self.failed = Some(why),
        }
        true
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

    /// Where the card is in a window of `size`.
    pub fn card(size: (usize, usize), scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        let (wide, high) = (size.0 as i32, size.1 as i32);
        let margin = px(if wide < px(460.) { 8. } else { 24. });
        let width = px(WIDTH).min(wide - 2 * margin).max(0);
        let height = px(TALL).min(high - 2 * px(8.)).max(0);
        let y = px(90.).min((high - height) / 3).max(px(8.));
        Rect { x: (wide - width) / 2, y, width, height }
    }

    fn form(&self, card: Rect, scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let pad = px(if card.width < px(420.) { 12. } else { 18. });
        let inner = (card.width - 2 * pad).max(0);
        let title = Rect { x: card.x + pad, y: card.y + px(14.), width: inner - px(48.), height: px(26.) };
        // Esc in a cap, as Settings has it.
        let close_w = the::close_wide(scale);
        let close = Rect { x: card.x + card.width - pad + px(4.) - close_w, y: title.y + (title.height - px(24.)) / 2, width: close_w, height: px(24.) };
        let words = Rect { x: card.x + pad, y: card.y + px(TOP), width: inner, height: px(FIELD) };
        let side = px(26.);
        let word = Rect { x: words.x + words.width - px(5.) - side, y: words.y + (words.height - side) / 2, width: side, height: side };
        let case = Rect { x: word.x - px(4.) - side, ..word };
        let files = Rect { x: words.x, y: words.y + words.height + px(8.), width: inner, height: px(FILES) };
        let status = Rect { x: words.x, y: files.y + files.height + px(6.), width: inner, height: px(STATUS) };
        let list = Rect { x: card.x, y: status.y + status.height, width: card.width, height: (card.y + card.height - px(FOOT) - status.y - status.height).max(0) };
        let foot = Rect { x: card.x + pad, y: card.y + card.height - px(FOOT), width: inner, height: px(FOOT) };
        let rows = self.rows();
        let mut y = list.y;
        let mut laid = Vec::with_capacity(rows.len());
        for row in rows {
            let height = px(if matches!(row, Row::Head(_)) { HEAD } else { ROW });
            laid.push((row, Rect { x: card.x + pad - px(6.), y, width: inner + px(12.), height }));
            y += height;
        }
        let total = y - list.y;
        let most = (total + px(6.) - list.height).max(0);
        let scrolled = px(self.top).clamp(0, most);
        for (_, rect) in &mut laid {
            rect.y -= scrolled;
        }
        Form { card, title, close, words, case, word, files, status, list, foot, rows: laid, scrolled, most }
    }

    fn at(form: &Form, x: f64, y: f64) -> Option<Part> {
        if form.close.contains(x, y) {
            return Some(Part::Close);
        }
        if form.case.contains(x, y) {
            return Some(Part::Case);
        }
        if form.word.contains(x, y) {
            return Some(Part::Word);
        }
        if form.words.contains(x, y) {
            return Some(Part::Words);
        }
        if form.files.contains(x, y) {
            return Some(Part::Files);
        }
        if !form.list.contains(x, y) {
            return None;
        }
        form.rows.iter().find(|(_, r)| r.contains(x, y)).and_then(|(row, _)| match row {
            Row::Head(f) => Some(Part::Head(*f)),
            Row::Line(f, l) => Some(Part::Line(*f, *l)),
            Row::More(_) => None,
        })
    }

    /// Scrolls the line with the keyboard into sight.
    fn reveal(&mut self, card: Rect, scale: f64) {
        let form = self.form(card, scale);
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

    pub fn input(&mut self, view: View, event: &Event, card: Rect, scale: f64) -> Outcome {
        let form = self.form(card, scale);
        let before = self.question();
        let outcome = match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(view, key, &form, scale),
            Event::Text(text) | Event::Paste(text) => {
                let field = if self.in_files { &mut self.files } else { &mut self.words };
                field.clear_composing();
                // One line: what comes after a line's end is not looked for.
                let text = text.lines().next().unwrap_or_default();
                field.insert(text, matches!(event, Event::Paste(_)));
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                let field = if self.in_files { &mut self.files } else { &mut self.words };
                field.composing.clone_from(text);
                field.composing_cursor = *selected;
                Outcome::Stay
            }
            Event::Scroll(scroll) if form.card.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                self.top = (self.top - by).clamp(0., f64::from(form.most) / scale);
                self.hover = None;
                Outcome::Stay
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                Outcome::Stay
            }
            Event::Mouse(mouse) => self.mouse(mouse, &form, scale),
            _ => Outcome::Stay,
        };
        if self.question() != before {
            self.ask(view);
        }
        if matches!(event, Event::Key(key) if key.kind == Some(KeyKind::Down)) {
            self.reveal(card, scale);
        }
        outcome
    }

    fn key(&mut self, view: View, key: &window::Key, form: &Form, scale: f64) -> Outcome {
        let rows: Vec<Row> = form.rows.iter().map(|(row, _)| *row).collect();
        let lines: Vec<(usize, usize)> = rows.iter().filter_map(|row| if let Row::Line(f, l) = row { Some((*f, *l)) } else { None }).collect();
        let chosen = self.chosen(&rows);
        let place = chosen.and_then(|at| lines.iter().position(|line| *line == at)).unwrap_or(0);
        let page = ((f64::from(form.list.height) / (ROW * scale)) as usize).max(1);
        if key.composing {
            let field = if self.in_files { &mut self.files } else { &mut self.words };
            field.edit_key(view, key);
            return Outcome::Stay;
        }
        // What the key means here, as the table of each place's keys says:
        // ⌥⌘C and ⌥⌘W as VS Code has them.
        match place_keys::place("find-in-project").and_then(|here| here.act(key, |_| true)) {
            Some("close") => return Outcome::Close,
            // Tab goes between the words and the pattern of files.
            Some("files") => {
                self.in_files = !self.in_files;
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
        let field = if self.in_files { &mut self.files } else { &mut self.words };
        field.edit_key(view, key);
        Outcome::Stay
    }

    fn mouse(&mut self, mouse: &window::Mouse, form: &Form, scale: f64) -> Outcome {
        let part = Self::at(form, mouse.x, mouse.y);
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(Self::pointer_for(part));
                self.hover = part;
            }
            MouseKind::Down if mouse.button == 0 => {
                if !form.card.contains(mouse.x, mouse.y) {
                    return Outcome::Close;
                }
                let shift = mouse.modifiers & modifiers::SHIFT != 0;
                match part {
                    Some(Part::Words) => {
                        self.in_files = false;
                        self.words.locate_in(Style::Entry, mouse.x, Self::words_text(form, scale), scale, shift, mouse.clicks);
                        self.words.dragging = true;
                    }
                    Some(Part::Files) => {
                        self.in_files = true;
                        self.files.locate_in(Style::Entry, mouse.x, Self::files_text(form, scale), scale, shift, mouse.clicks);
                        self.files.dragging = true;
                    }
                    _ => self.held = part,
                }
            }
            MouseKind::Dragged if self.words.dragging => self.words.locate_in(Style::Entry, mouse.x, Self::words_text(form, scale), scale, true, 1),
            MouseKind::Dragged if self.files.dragging => self.files.locate_in(Style::Entry, mouse.x, Self::files_text(form, scale), scale, true, 1),
            MouseKind::Up if mouse.button == 0 => {
                (self.words.dragging, self.files.dragging) = (false, false);
                if let Some(held) = self.held.take().filter(|held| Some(*held) == part) {
                    return self.press(held, mouse.modifiers & modifiers::COMMAND != 0);
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn press(&mut self, part: Part, command: bool) -> Outcome {
        match part {
            Part::Close => Outcome::Close,
            Part::Case => {
                self.case = !self.case;
                Outcome::Stay
            }
            Part::Word => {
                self.word = !self.word;
                Outcome::Stay
            }
            Part::Head(f) => {
                if !self.folded.remove(&f) {
                    self.folded.insert(f);
                }
                Outcome::Stay
            }
            Part::Line(f, l) => {
                self.at = Some((f, l));
                self.opened(f, l, command)
            }
            Part::Words | Part::Files => Outcome::Stay,
        }
    }

    fn pointer_for(part: Option<Part>) -> Pointer {
        match part {
            Some(Part::Words | Part::Files) => Pointer::Text,
            Some(_) => Pointer::Link,
            None => Pointer::Arrow,
        }
    }

    pub fn pointer(&self, card: Rect, scale: f64, x: f64, y: f64) -> Pointer {
        Self::pointer_for(Self::at(&self.form(card, scale), x, y))
    }

    fn words_text(form: &Form, scale: f64) -> Rect {
        let lead = (34. * scale).round() as i32;
        Rect { x: form.words.x + lead, width: form.case.x - form.words.x - lead - (6. * scale).round() as i32, ..form.words }
    }

    fn files_text(form: &Form, scale: f64) -> Rect {
        let lead = (34. * scale).round() as i32;
        Rect { x: form.files.x + lead, width: form.files.width - lead - (8. * scale).round() as i32, ..form.files }
    }

    /// The line under the fields: what is being done, or what was found.
    fn status(&self) -> (String, bool) {
        if let Some(why) = &self.failed {
            return (why.clone(), true);
        }
        if self.words.value.trim().is_empty() {
            return ("Type to search across the project’s files.".into(), false);
        }
        let current = self.answered.as_ref() == Some(&self.question());
        match &self.answer {
            Some(answer) if current || self.asking.is_none() => (said(answer, !self.files.value.trim().is_empty()), false),
            _ => ("Searching…".into(), false),
        }
    }

    pub fn draw(&self, card: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let c = &theme.chrome;
        let form = self.form(card, scale);
        let mut p = Paint { marks, scale };
        p.text(form.title, &format!("Find in {}", self.place.title), Style::Dialog, Align::Start, c.label);
        the::close(&mut p, form.close, self.hover == Some(Part::Close), theme);
        // The words, with their two switches: the window's search field.
        the::search(&mut p, form.words, "", true, "", State::REST.focused(!self.in_files), theme);
        let caret_words = self.words.paint_in(Style::Entry, &mut p, theme, Self::words_text(&form, scale), !self.in_files, "Find in the project’s files");
        for (part, on, label) in [(Part::Case, self.case, "Aa"), (Part::Word, self.word, "ab")] {
            let r = if part == Part::Case { form.case } else { form.word };
            let over = self.hover == Some(part);
            // A toggle as the window's are: the ink's face while on.
            if on {
                p.fill(r, scale::HIGHLIGHT, tint(theme.accent(), 0x40));
                the::edge(&mut p, r, scale::HIGHLIGHT, tint(theme.accent(), 0x99));
            } else if over {
                p.fill(r, scale::HIGHLIGHT, theme.over());
            }
            p.text(r, label, Style::Message, Align::Center, if on || over { c.label } else { c.secondary });
            if part == Part::Word {
                let w = (Style::Message.wide("ab") * scale).ceil() as i32;
                p.fill(Rect { x: r.x + (r.width - w) / 2, y: r.y + r.height - p.px(6.), width: w, height: p.px(1.).max(1) }, 0., tint(if on || over { c.label } else { c.secondary }, 0xff));
            }
        }
        // The pattern of files.
        the::field(&mut p, form.files, State::REST.focused(self.in_files), theme);
        p.sized(Rect { x: form.files.x + p.px(9.), width: p.px(18.), ..form.files }, Icon::File, 13., c.tertiary);
        let caret_files = self.files.paint_in(Style::Entry, &mut p, theme, Self::files_text(&form, scale), self.in_files, "Files to read, such as *.rs, src/** or !tests");
        let (status, bad) = self.status();
        p.text(form.status, &status, Style::Note, Align::Start, if bad { theme.status_label("error") } else { c.secondary });
        if form.scrolled > 0 {
            p.fill(Rect { y: form.list.y - p.px(1.), height: p.px(1.), ..form.list }, 0., theme.edge());
        }
        p.marks.push(Mark::Clip(Some(form.list)));
        let chosen = self.chosen(&form.rows.iter().map(|(row, _)| *row).collect::<Vec<_>>());
        let answer = self.answer.as_ref();
        let stale = self.answered.as_ref() != Some(&self.question());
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
                    p.sized(Rect { x: r.x + p.px(4.), width: p.px(14.), ..*r }, fold, 10., c.tertiary);
                    p.sized(Rect { x: r.x + p.px(20.), width: p.px(16.), ..*r }, Icon::File, 13., c.secondary);
                    let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
                    let x = r.x + p.px(42.);
                    let count = file.lines.len() + file.more;
                    let count = count.to_string();
                    let count_w = (Style::Count.wide(&count) * scale).ceil() as i32 + p.px(14.);
                    let name_w = ((Style::Title.wide(name) * scale).ceil() as i32).min(r.x + r.width - count_w - x);
                    p.text(Rect { x, width: name_w, ..*r }, name, Style::Title, Align::Start, c.label);
                    let fx = x + name_w + p.px(8.);
                    p.text(Rect { x: fx, width: r.x + r.width - count_w - fx - p.px(8.), ..*r }, folder, Style::Note, Align::Start, c.tertiary);
                    let pill = Rect { x: r.x + r.width - count_w - p.px(4.), y: r.y + (r.height - p.px(18.)) / 2, width: count_w, height: p.px(18.) };
                    p.fill(pill, 9., theme.over());
                    the::edge(&mut p, pill, 9., theme.edge());
                    p.text(pill, &count, Style::Count, Align::Center, c.secondary);
                }
                Row::Line(f, l) => {
                    let Some((_, line)) = self.line_of(f, l) else { continue };
                    if chosen == Some((f, l)) || self.hover == Some(Part::Line(f, l)) {
                        p.fill(*r, scale::HIGHLIGHT, theme.over());
                    }
                    let number = line.number.to_string();
                    let gutter = p.px(76.);
                    p.text(Rect { x: r.x + p.px(6.), width: gutter - p.px(14.), ..*r }, &number, Style::Code, Align::End, c.tertiary);
                    let text = Rect { x: r.x + gutter, width: r.width - gutter - p.px(8.), ..*r };
                    // The words, marked under the line's text.
                    for (at, end) in &line.spots {
                        let (Some(before), Some(spot)) = (line.text.get(..*at), line.text.get(*at..*end)) else { continue };
                        let x = text.x + (Style::Code.wide(before) * scale).round() as i32;
                        let w = ((Style::Code.wide(spot) * scale).round() as i32).max(p.px(2.));
                        if x >= text.x + text.width {
                            break;
                        }
                        let w = w.min(text.x + text.width - x);
                        let ink = if theme.is_dark() { [0xe8, 0xb3, 0x39] } else { [0xf2, 0xc9, 0x4c] };
                        p.fill(Rect { x, y: r.y + p.px(4.), width: w, height: r.height - p.px(8.) }, 3., tint(ink, if theme.is_dark() { 0x55 } else { 0x88 }));
                    }
                    p.text(text, &line.text, Style::Code, Align::Start, if stale { c.secondary } else { c.label });
                }
                Row::More(f) => {
                    let Some(file) = answer.and_then(|answer| answer.files.get(f)) else { continue };
                    let words = format!("{} more {} in this file", file.more, if file.more == 1 { "line" } else { "lines" });
                    p.text(Rect { x: r.x + p.px(76.), width: r.width - p.px(84.), ..*r }, &words, Style::Note, Align::Start, c.tertiary);
                }
            }
        }
        p.marks.push(Mark::Clip(None));
        if form.most > 0 {
            let track = form.list;
            let height = (track.height * track.height / (track.height + form.most)).max(p.px(24.));
            let y = track.y + (track.height - height) * form.scrolled / form.most;
            p.fill(Rect { x: form.card.x + form.card.width - p.px(6.), y, width: p.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
        }
        p.fill(Rect { y: form.foot.y, height: p.px(1.).max(1), ..form.foot }, 0., theme.edge());
        let hint = format!("↑↓ Choose   Return Open   {} Open in Your Editor   Tab Files   {} Match Case   {} Whole Word", keys("⌘Return", "Ctrl+Return"), keys("⌥⌘C", "Ctrl+Alt+C"), keys("⌥⌘W", "Ctrl+Alt+W"));
        p.text(form.foot, &hint, Style::Note, Align::Start, c.tertiary);
        if self.in_files { caret_files } else { caret_words }
    }

    pub fn describe(&self, card: Rect, scale: f64) -> String {
        let form = self.form(card, scale);
        let mut out = format!("find-in-project card {} {}\n", form.card, self.place.title);
        let _ = writeln!(out, "find-in-project words {}{} text {}", form.words, if self.in_files { "" } else { " focused" }, self.words.value);
        let _ = writeln!(out, "find-in-project case {}{}", form.case, if self.case { " on" } else { "" });
        let _ = writeln!(out, "find-in-project word {}{}", form.word, if self.word { " on" } else { "" });
        let _ = writeln!(out, "find-in-project files {}{} text {}", form.files, if self.in_files { " focused" } else { "" }, self.files.value);
        let (status, _) = self.status();
        let by = self.answer.as_ref().map_or("", |answer| answer.by.as_str());
        let _ = writeln!(out, "find-in-project status {} {status}{}", form.status, if by.is_empty() { String::new() } else { format!(" | {by}") });
        let rows: Vec<Row> = form.rows.iter().map(|(row, _)| *row).collect();
        let chosen = self.chosen(&rows);
        let seen = |r: &Rect| r.y >= form.list.y && r.y + r.height <= form.list.y + form.list.height;
        for (row, r) in form.rows.iter().filter(|(_, r)| seen(r)) {
            match *row {
                Row::Head(f) => {
                    if let Some(file) = self.answer.as_ref().and_then(|answer| answer.files.get(f)) {
                        let _ = writeln!(out, "find-in-project-file {} {r} {}{}", file.path, file.lines.len() + file.more, if self.folded.contains(&f) { " folded" } else { "" });
                    }
                }
                Row::Line(f, l) => {
                    if let Some((file, line)) = self.line_of(f, l) {
                        let marked: Vec<&str> = line.spots.iter().filter_map(|(at, end)| line.text.get(*at..*end)).collect();
                        let _ = writeln!(out, "find-in-project-line {}:{} {r}{} {} | {}", file.path, line.number, if chosen == Some((f, l)) { " chosen" } else { "" }, line.text, marked.join(" "));
                    }
                }
                Row::More(f) => {
                    if let Some(file) = self.answer.as_ref().and_then(|answer| answer.files.get(f)) {
                        let _ = writeln!(out, "find-in-project-more {} {r} {}", file.path, file.more);
                    }
                }
            }
        }
        out
    }
}

struct Form {
    card: Rect,
    title: Rect,
    close: Rect,
    words: Rect,
    case: Rect,
    word: Rect,
    files: Rect,
    status: Rect,
    list: Rect,
    foot: Rect,
    rows: Vec<(Row, Rect)>,
    scrolled: i32,
    most: i32,
}

/// Keys as this computer's keyboard names them.
fn keys(mac: &'static str, linux: &'static str) -> &'static str {
    if cfg!(target_os = "linux") { linux } else { mac }
}

/// What is said of an answer: how much, in how many files, and why less
/// than there is where it stopped.
pub fn said(answer: &Answer, pattern: bool) -> String {
    let files = answer.files.len();
    if answer.lines == 0 {
        return match (answer.complete, pattern) {
            (false, _) => format!("No results found before {}. Narrow the words or the files.", answer.why),
            (true, true) => "No results found in files of that pattern.".into(),
            (true, false) => "No results found.".into(),
        };
    }
    let plural = |n: usize, one: &str, many: &str| format!("{} {}", thousands(n), if n == 1 { one } else { many });
    let found = format!("{} in {}", plural(answer.matches, "result", "results"), plural(files, "file", "files"));
    if answer.complete { found } else { format!("{found}. Stopped at {}: narrow the words or the files.", answer.why) }
}

fn thousands(n: usize) -> String {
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
/// Find in Project.
fn older(connection: &Connection) -> String {
    match connection.name() {
        "local" => "Update Moonship on this computer to find in its projects.".into(),
        name => format!("Update Moonship on {name} to find in its projects."),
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
        assert_eq!((answer.lines, answer.matches, answer.complete), (2, 3, true));
        assert_eq!(Answer::read("{}"), None);
        assert_eq!(Answer::read("not json"), None);
    }

    #[test]
    fn what_is_found_is_said_with_its_counts_and_why_it_stopped() {
        let file = Found { path: "a".into(), more: 0, lines: vec![Line::default()] };
        let answer = Answer { files: vec![file.clone(), file], lines: 2, matches: 1234, complete: true, ..Answer::default() };
        assert_eq!(said(&answer, false), "1,234 results in 2 files");
        let cut = Answer { complete: false, why: "more than 2,000 lines".into(), ..answer.clone() };
        assert_eq!(said(&cut, false), "1,234 results in 2 files. Stopped at more than 2,000 lines: narrow the words or the files.");
        assert_eq!(said(&Answer { complete: true, ..Answer::default() }, true), "No results found in files of that pattern.");
        assert_eq!(said(&Answer { complete: true, ..Answer::default() }, false), "No results found.");
    }
}
