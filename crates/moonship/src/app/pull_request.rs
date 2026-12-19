//! The card that opens a pull request: its title, what it says, and where it
//! goes. The computer proposes the words from the commits. What the user has
//! written is never replaced, and closed without opening anything it is
//! there again the next time.
use super::{
    card::{self, Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    multiline::Editor,
    picker,
    projects::{read, request, text},
    renderer::{Align, Mark},
    shipping::Pull,
    sidebar::{Bar, Rect},
    text_field::visible,
    theme::Theme,
    writer::{self, Button, Kind, Writer, Writing, Written},
};
use crate::projects::{CHANGED, CHECK, UNSURE};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};
use std::{
    fmt::Write as _,
    sync::mpsc,
    time::{Duration, Instant},
};

/// Where a pull request goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Way {
    pub repo: String,
    pub branch: String,
    pub base: String,
}

/// What the user had written when the card was closed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    title: Option<String>,
    body: Option<String>,
    draft: bool,
}

/// What the computer proposes, with the key that says yes to it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Offer {
    key: String,
    way: Way,
    title: String,
    body: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Offer(Offer),
    /// It is open, whoever opened it.
    Open(Pull),
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Title,
    Body,
    Draft,
    Open,
    /// The agent's button in the title's corner.
    Write,
}

pub enum Outcome {
    Stay,
    Close,
}

struct Job {
    /// It opens the pull request, and does not only read.
    opens: bool,
    since: Instant,
    answer: mpsc::Receiver<Answer>,
}

pub struct PullRequest {
    pub connection: Connection,
    pub id: String,
    /// The project, for its tile.
    root: String,
    project: String,
    way: Way,
    title: Editor,
    body: Editor,
    draft: bool,
    /// Whether the title and the words are the user's by now.
    written: (bool, bool),
    key: Option<String>,
    job: Option<Job>,
    says: Option<String>,
    focus: Part,
    hover: Option<Part>,
    held: Option<Part>,
    /// Who writes the title and description where an agent can, as the
    /// window finds it, and while it writes.
    pub writer: Option<Writer>,
    writing: Option<Writing>,
}

const PAD: f64 = 18.;
const GAP: f64 = 6.;
const CHIP: f64 = 30.;
const HIGH: f64 = 32.;
/// The room for what it says, and the least of it in a low window.
const BODY: f64 = 122.;
const LEAST: f64 = 22.;
const PATIENCE: Duration = Duration::from_millis(300);
/// How long GitHub gets to show what it opened without saying so.
const SOON: Duration = Duration::from_secs(2);
const SILENT: &str = "GitHub didn’t answer. Nothing is sent twice: try again.";
const LOST: &str = "The connection broke off. Nothing is sent twice: try again.";

struct Form {
    card: Rect,
    title: Rect,
    rule: i32,
    body: Rect,
    repo: Rect,
    base: Rect,
    draft: Rect,
    open: Rect,
    note: Option<Rect>,
    /// The agent's button, and the room of the title's text beside it.
    write: Option<Rect>,
    words: Rect,
}

/// What a computer answers to the question for the form, or to a yes to it.
fn parse(body: &str) -> Option<Answer> {
    let root = read(body)?;
    if let Some(pull) = root.get("pr") {
        return Pull::read(body, pull).map(Answer::Open);
    }
    Some(Answer::Offer(Offer {
        key: text(&root, "key")?,
        way: Way { repo: text(&root, "repo")?, branch: text(&root, "branch")?, base: text(&root, "base")? },
        title: text(&root, "title")?,
        // It can have lines of its own, so it is taken as it is.
        body: root.get("body")?.as_str()?.to_owned(),
    }))
}

fn ask(connection: &Connection, args: &[&str]) -> Answer {
    match request(connection, args).map(|body| parse(&body)) {
        Ok(Some(answer)) => answer,
        Ok(None) => Answer::Failed("Update Moonship on this computer to open pull requests.".into()),
        // There is nothing to refresh on the card, but a button to try again.
        Err(reason) => Answer::Failed(reason.replace(" refresh", " try again")),
    }
}

/// Opens it as the user wrote it. A key is refused before anything is done
/// once the branch moved, as it does when an agent commits: then the form is
/// asked for once more, and it must still go the same way. Nothing else is
/// ever tried twice. Where no answer comes it may be open all the same, and
/// the form tells.
fn open(connection: &Connection, id: &str, key: Option<String>, way: &Way, [mode, title, body]: [&str; 3]) -> Answer {
    let confirm = |key: &str| {
        let answer = ask(connection, &["pr", id, key, mode, title, body]);
        let why = match &answer {
            Answer::Failed(reason) if reason == UNSURE => SILENT,
            Answer::Failed(reason) if reason == CHECK => LOST,
            _ => return answer,
        };
        std::thread::sleep(SOON);
        match ask(connection, &["pr", id]) {
            Answer::Open(pull) => Answer::Open(pull),
            _ => Answer::Failed(why.into()),
        }
    };
    if let Some(key) = key {
        match confirm(&key) {
            Answer::Failed(reason) if reason == CHANGED => {}
            answer => return answer,
        }
    }
    match ask(connection, &["pr", id]) {
        Answer::Offer(offer) if offer.way == *way => confirm(&offer.key),
        Answer::Offer(_) => Answer::Failed(CHANGED.into()),
        answer => answer,
    }
}

impl PullRequest {
    pub fn open(view: View, connection: Connection, id: String, (root, project): (String, String), way: Way, kept: Option<Draft>) -> Self {
        let kept = kept.unwrap_or_default();
        let written = (kept.title.is_some(), kept.body.is_some());
        let mut card = Self {
            connection,
            id,
            root,
            project,
            way,
            title: Editor::title(kept.title.unwrap_or_default()),
            body: Editor::body(kept.body.unwrap_or_default()),
            draft: kept.draft,
            written,
            key: None,
            job: None,
            says: None,
            focus: Part::Title,
            hover: None,
            held: None,
            writer: None,
            writing: None,
        };
        card.start(view, false);
        card
    }

    /// What is worth keeping of it, if anything is.
    pub fn kept(&self) -> Option<Draft> {
        let draft = Draft {
            title: self.written.0.then(|| self.title.field.value.clone()),
            body: self.written.1.then(|| self.body.field.value.clone()),
            draft: self.draft,
        };
        (draft != Draft::default()).then_some(draft)
    }

    /// Whether the pull request is on its way. The card can be closed then.
    pub fn opening(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.opens)
    }

    fn start(&mut self, view: View, opens: bool) {
        let (tx, answer) = mpsc::channel();
        let (connection, id, key, way) = (self.connection.clone(), self.id.clone(), self.key.clone(), self.way.clone());
        let (title, body) = (self.title.field.value.trim().to_owned(), self.body.field.value.trim_end().to_owned());
        let mode = if self.draft { "draft" } else { "ready" };
        let waker = view.waker();
        let work = move || {
            let answer = if opens { open(&connection, &id, key, &way, [mode, &title, &body]) } else { ask(&connection, &["pr", &id]) };
            if tx.send(answer).is_ok() {
                waker.wake();
            }
        };
        view.waker().wake_after(PATIENCE + Duration::from_millis(2));
        self.says = None;
        match std::thread::Builder::new().name("pull-request".into()).spawn(work) {
            Ok(_) => self.job = Some(Job { opens, since: Instant::now(), answer }),
            Err(_) => self.says = Some("This computer has no room for another task right now.".into()),
        }
    }

    /// The agent's button as it stands now.
    fn button(&self) -> Option<Button> {
        let writer = self.writer.as_ref()?;
        Some(Button { by: writer.title.clone(), writing: self.writing.is_some() })
    }

    /// Why the agent is not to write now, if so: the person's own words
    /// are never written over.
    fn why_not_write(&self) -> Option<&'static str> {
        let own = |(written, editor): (bool, &Editor)| written && !editor.field.value.trim().is_empty();
        if self.opening() {
            Some("It is on its way to GitHub.")
        } else if own((self.written.0, &self.title)) || own((self.written.1, &self.body)) {
            Some("Your words stay: empty the title and description to have them written anew.")
        } else {
            None
        }
    }

    /// The agent's button was pressed: it writes, or stops writing.
    fn write_with_agent(&mut self, view: View) {
        if let Some(writing) = &self.writing {
            writing.stop();
            return;
        }
        if self.why_not_write().is_some() {
            return;
        }
        let Some(writer) = self.writer.clone() else { return };
        self.says = None;
        self.writing = Writing::start(view, self.connection.clone(), self.id.clone(), Kind::Pull, &writer, Vec::new(), String::new());
        if self.writing.is_none() {
            self.says = Some("This computer has no room for another task right now.".into());
        }
    }

    /// Takes what the agent wrote: the person's to correct from then on.
    fn take_written(&mut self, view: View) {
        let Some(written) = self.writing.as_ref().and_then(Writing::poll) else { return };
        self.writing = None;
        view.request_frame();
        match written {
            Ok(Written::Pull { title, body }) => {
                self.title = Editor::title(title);
                self.body = Editor::body(body);
                self.body.field.set_cursor(0, false);
                self.written = (true, true);
                self.focus = Part::Title;
            }
            Ok(Written::Message(_)) => {}
            Err(reason) => self.says = Some(reason),
        }
    }

    /// Takes what the computer answered. The pull request, once it is open.
    pub fn wake(&mut self, view: View) -> Option<Result<Pull, String>> {
        self.take_written(view);
        let job = self.job.as_ref()?;
        let answer = match job.answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                if job.since.elapsed() >= PATIENCE {
                    view.request_frame();
                }
                return None;
            }
            Err(_) => Answer::Failed(LOST.into()),
            Ok(answer) => answer,
        };
        let opens = self.job.take().is_some_and(|job| job.opens);
        view.request_frame();
        self.take(answer, opens)
    }

    fn take(&mut self, answer: Answer, opens: bool) -> Option<Result<Pull, String>> {
        match answer {
            Answer::Open(pull) => return Some(Ok(pull)),
            Answer::Offer(offer) => {
                (self.key, self.way) = (Some(offer.key), offer.way);
                // Only what nobody has touched is filled in.
                if !self.written.0 {
                    self.title = Editor::title(offer.title);
                }
                if !self.written.1 {
                    self.body = Editor::body(offer.body);
                    self.body.field.set_cursor(0, false);
                }
            }
            Answer::Failed(reason) => {
                self.key = None;
                self.says = Some(reason.clone());
                return opens.then_some(Err(reason));
            }
        }
        None
    }

    fn lost(&self) -> bool {
        self.connection.disconnected()
    }

    /// Whether Open has something to do: the form is known and says
    /// something, or could not be had and is asked for again.
    fn ready(&self) -> bool {
        let said = !self.title.field.value.trim().is_empty();
        !self.lost() && self.job.is_none() && (said || self.key.is_none())
    }

    fn label(&self) -> &'static str {
        match (self.opening(), self.key.is_none() && self.says.is_some() && self.title.field.value.trim().is_empty()) {
            (true, _) => "Opening…",
            (_, true) => "Try again",
            _ => "Open pull request",
        }
    }

    /// It takes long enough for an arc to turn.
    pub fn turns(&self) -> bool {
        self.writing.is_some() || self.waits()
    }

    /// Its computer takes long enough to open it for the button's arc to turn.
    fn waits(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.opens || job.since.elapsed() >= PATIENCE)
    }

    fn note(&self) -> Option<(String, bool)> {
        if self.lost() {
            let name = if self.connection.remote() { self.connection.name() } else { "This computer" };
            return Some((format!("{name} is not connected."), true));
        }
        self.says.clone().map(|says| (says, true))
    }

    fn form(&self, size: (usize, usize), scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let wide = picker::place(size, scale, px(100.)).width - 2 * px(PAD);
        let repo = px(7. + 18. + 7. + Style::Tab.wide(&visible(&self.way.repo)) + 11.);
        let base = px(10. + 14. + 7. + Style::Tab.wide(&self.into()) + 11.);
        let draft = px(10. + Style::Tab.wide("Draft") + 8. + super::theme::scale::SWITCH.0 + 8.);
        let open = px(13. + 14. + 8. + Style::Heading.wide("Open pull request") + 8. + Style::Heading.wide(key()) + 14.);
        let gap = px(GAP);
        // Where the card is too narrow the button has a row of its own, and
        // the longest name gives way.
        let two = repo + base + draft + 3 * gap + open > wide;
        let mut widths = [repo, base, draft];
        while widths.iter().sum::<i32>() + 2 * gap > wide {
            let Some(longest) = widths[..2].iter_mut().max().filter(|width| **width > px(48.)) else { break };
            *longest -= 1;
        }
        let note = if self.note().is_some() { px(26.) } else { 0 };
        let most = size.1 as i32 - 2 * px(8.);
        let foot = px(10. + HIGH) + if two { px(CHIP) + gap } else { 0 } + note + px(PAD);
        let around = px(PAD) + px(8.) + px(1.).max(1) + px(10.);
        // A title of several lines gives way to what is under it.
        let title = self.title.height(wide, scale).min(px(4. + 3. * 22.)).min((most - foot - around - px(LEAST)).max(px(4. + 22.)));
        let room = (most - around - title - foot).max(px(LEAST));
        let body = self.body.height(wide, scale).max(px(BODY)).min((size.1 as i32 / 2).max(px(BODY))).min(room);
        let card = picker::place(size, scale, around + title + body + foot);
        let x = card.x + px(PAD);
        let title = Rect { x, y: card.y + px(PAD), width: wide, height: title };
        let rule = title.y + title.height + px(8.);
        let body = Rect { x, y: rule + px(1.).max(1) + px(10.), width: wide, height: body };
        let row = body.y + body.height + px(10.);
        let last = if two { row + px(CHIP) + gap } else { row };
        let chip = |x: i32, width: i32| Rect { x, y: row + px(1.), width, height: px(CHIP) };
        let repo = chip(x, widths[0]);
        let base = chip(repo.x + repo.width + gap, widths[1]);
        let draft = chip(base.x + base.width + gap, widths[2]);
        let open = Rect { x: x + (wide - open).max(0), y: last, width: open.min(wide), height: px(HIGH) };
        let note = (note > 0).then(|| Rect { x: x + px(4.), y: open.y + open.height + px(8.), width: wide - px(8.), height: px(18.) });
        let (words, write) = writer::corner(title, scale, self.button().as_ref());
        Form { card, title, rule, body, repo, base, draft, open, note, write, words }
    }

    fn into(&self) -> String {
        format!("into {}", visible(&self.way.base))
    }

    fn at(&self, form: &Form, x: f64, y: f64) -> Option<Part> {
        if form.write.is_some_and(|rect| rect.contains(x, y)) {
            return Some(Part::Write);
        }
        let parts = [(Part::Draft, form.draft), (Part::Open, form.open), (Part::Title, form.words), (Part::Body, form.body)];
        parts.into_iter().find(|(_, rect)| rect.contains(x, y)).map(|(part, _)| part)
    }

    /// The field that is written in, and where it is.
    fn field(&mut self, form: &Form) -> Option<(&mut Editor, Rect)> {
        match self.focus {
            Part::Title => Some((&mut self.title, form.words)),
            Part::Body => Some((&mut self.body, form.body)),
            Part::Draft | Part::Open | Part::Write => None,
        }
    }

    pub fn select_all(&mut self) {
        match self.focus {
            Part::Title => self.title.select_all(),
            Part::Body => self.body.select_all(),
            Part::Draft | Part::Open | Part::Write => {}
        }
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let form = self.form(size, scale);
        // What is sent is no more to change, nor what the agent writes.
        let frozen = self.opening() || self.writing.is_some();
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => return self.key(view, key, &form, scale, frozen),
            Event::Text(words) | Event::Paste(words) if !frozen => self.write(words),
            Event::Marked { text, selected } if !frozen => {
                if let Some((editor, _)) = self.field(&form) {
                    editor.field.composing.clone_from(text);
                    editor.field.composing_cursor = *selected;
                }
            }
            Event::Copy => {
                if let Some(words) = self.field(&form).and_then(|(editor, _)| editor.field.selected_text().map(str::to_owned)) {
                    let _ = view.set_pasteboard_text(&words);
                }
            }
            Event::Scroll(scroll) if form.body.contains(scroll.x, scroll.y) => self.body.scroll(scroll.dy, scroll.precise, form.body, scale),
            Event::Scroll(scroll) if form.words.contains(scroll.x, scroll.y) => self.title.scroll(scroll.dy, scroll.precise, form.words, scale),
            Event::Left => (self.hover, self.held) = (None, None),
            Event::Mouse(mouse) => {
                let over_button = form.write.is_some_and(|rect| rect.contains(mouse.x, mouse.y));
                for (part, editor, rect) in [(Part::Title, &mut self.title, form.words), (Part::Body, &mut self.body, form.body)] {
                    if !over_button && !frozen && editor.mouse(mouse, rect, scale) {
                        self.focus = part;
                        return Outcome::Stay;
                    }
                }
                let part = self.at(&form, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match part {
                            Some(Part::Title | Part::Body) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        let said = [(form.repo, format!("github.com/{}", self.way.repo)), (form.base, format!("{} into {}", self.way.branch, self.way.base))];
                        let tip = said.iter().find(|(rect, _)| rect.contains(mouse.x, mouse.y)).map(|(_, says)| says.clone());
                        let writes = (part == Some(Part::Write)).then(|| self.button().map(|button| writer::tip(&button, Kind::Pull, self.why_not_write()))).flatten();
                        view.tool_tip(tip.or(writes).as_deref().or((part == Some(Part::Draft)).then_some("Not ready for a review yet")));
                        self.hover = part;
                    }
                    MouseKind::Down if mouse.button == 0 => {
                        if !form.card.contains(mouse.x, mouse.y) {
                            return Outcome::Close;
                        }
                        self.held = part;
                    }
                    MouseKind::Up => {
                        let held = self.held.take();
                        if held == part && let Some(part) = part {
                            self.press(view, part);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn press(&mut self, view: View, part: Part) {
        match part {
            Part::Draft if !self.opening() => {
                self.draft = !self.draft;
                self.focus = Part::Draft;
            }
            Part::Open if self.ready() && self.writing.is_none() => {
                // Without a title there is only the form to ask for again.
                let opens = !self.title.field.value.trim().is_empty();
                self.start(view, opens);
            }
            Part::Write => self.write_with_agent(view),
            _ => {}
        }
    }

    fn write(&mut self, words: &str) {
        let (editor, written, most) = match self.focus {
            Part::Title => (&mut self.title, &mut self.written.0, "A title holds up to 512 characters."),
            Part::Body => (&mut self.body, &mut self.written.1, "A description holds up to 24 KB."),
            Part::Draft | Part::Open | Part::Write => return,
        };
        let one = words.split(['\n', '\r']).map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ");
        let fits = editor.insert(if self.focus == Part::Title && words.contains(['\n', '\r']) { &one } else { words });
        *written = true;
        self.says = (!fits).then(|| most.to_owned());
    }

    fn key(&mut self, view: View, key: &Key, form: &Form, scale: f64, frozen: bool) -> Outcome {
        let held = key.modifiers;
        let primary = held & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && held & modifiers::CONTROL != 0;
        let enter = matches!(key.code, 0x24 | 0x4c);
        if !key.composing {
            match key.code {
                // Esc stops the agent first, and closes the card after.
                0x35 if self.writing.is_some() => {
                    if !key.repeat {
                        self.write_with_agent(view);
                    }
                    return Outcome::Stay;
                }
                0x35 => return if key.repeat { Outcome::Stay } else { Outcome::Close },
                _ if enter && primary => {
                    if !key.repeat {
                        self.press(view, Part::Open);
                    }
                    return Outcome::Stay;
                }
                0x30 => {
                    let mut order = vec![Part::Title, Part::Body, Part::Draft, Part::Open];
                    if form.write.is_some() {
                        order.insert(1, Part::Write);
                    }
                    let at = order.iter().position(|part| *part == self.focus).unwrap_or(0);
                    let by = if held & modifiers::SHIFT != 0 { order.len() - 1 } else { 1 };
                    self.focus = order[(at + by) % order.len()];
                    return Outcome::Stay;
                }
                _ if enter && self.focus == Part::Title => {
                    self.focus = Part::Body;
                    return Outcome::Stay;
                }
                _ if enter && self.focus == Part::Body && !frozen => {
                    self.write("\n");
                    return Outcome::Stay;
                }
                0x31 | 0x24 | 0x4c if matches!(self.focus, Part::Draft | Part::Open | Part::Write) => {
                    if !key.repeat {
                        self.press(view, self.focus);
                    }
                    return Outcome::Stay;
                }
                _ => {}
            }
        }
        // With a chip or the button chosen, typing goes on in the text.
        if matches!(self.focus, Part::Draft | Part::Open | Part::Write) {
            return Outcome::Stay;
        }
        if frozen && !(primary && key.base.eq_ignore_ascii_case("c")) {
            return Outcome::Stay;
        }
        let title = self.focus == Part::Title;
        let Some((editor, rect)) = self.field(form) else { return Outcome::Stay };
        let before = editor.field.value.clone();
        let fits = editor.key(view, key, rect, scale);
        if editor.field.value != before {
            if title { self.written.0 = true } else { self.written.1 = true }
            self.says = None;
        }
        if !fits {
            self.says = Some(if title { "A title holds up to 512 characters." } else { "A description holds up to 24 KB." }.into());
        }
        Outcome::Stay
    }

    /// Draws it over the window, and tells where the caret is.
    pub fn draw(&self, bar: &Bar, step: u8, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        picker::behind(size, theme, marks);
        let c = theme.chrome;
        let form = self.form(size, scale);
        card::frame(form.card, scale, theme, marks);
        let mut p = Paint { marks, scale };
        let writes = !self.opening() && self.writing.is_none();
        let by = self.writing.as_ref().map(|writing| format!("{} is writing…", writing.by));
        let title = self.title.draw_focused(&mut p, form.words, theme, by.as_deref().unwrap_or("Title"), writes && self.focus == Part::Title);
        p.fill(Rect { y: form.rule, height: p.px(1.).max(1), ..form.title }, 0., theme.edge());
        let body = self.body.draw_focused(&mut p, form.body, theme, if by.is_some() { "" } else { "What changes, and why" }, writes && self.focus == Part::Body);
        if let (Some(rect), Some(button)) = (form.write, self.button()) {
            if self.focus == Part::Write {
                card::ring(&mut p, rect, 6., theme);
            }
            writer::draw(&mut p, rect, theme, &button, self.why_not_write().is_none(), self.hover == Some(Part::Write), step);
        }
        // The window's chips: the control's face with its edge.
        let chip = |p: &mut Paint<'_, '_>, r: Rect, lit: bool| {
            p.fill(r, super::theme::scale::CONTROL, theme.over());
            if lit {
                p.fill(r, super::theme::scale::CONTROL, theme.over());
            }
            super::look::edge(p, r, super::theme::scale::CONTROL, theme.edge());
        };
        chip(&mut p, form.repo, false);
        let (letters, hue) = bar.tile(&self.root, &self.project);
        let (ink, under) = theme.hue(hue);
        let side = p.px(18.);
        let tile = Rect { x: form.repo.x + p.px(7.), y: form.repo.y + (form.repo.height - side) / 2, width: side, height: side };
        p.fill(tile, 5.5, under);
        p.text(tile, &letters, Style::Chip, Align::Center, ink);
        let name = |r: Rect, x: i32, p: &Paint<'_, '_>| Rect { x, width: r.x + r.width - p.px(10.) - x + 1, ..r };
        p.text(name(form.repo, tile.x + side + p.px(7.), &p), &visible(&self.way.repo), Style::Tab, Align::Start, c.label);
        chip(&mut p, form.base, false);
        p.sized(Rect { x: form.base.x + p.px(10.), width: p.px(14.), ..form.base }, Icon::Branch, 14., c.secondary);
        p.text(name(form.base, form.base.x + p.px(31.), &p), &self.into(), Style::Tab, Align::Start, c.label);
        chip(&mut p, form.draft, self.hover == Some(Part::Draft) && writes);
        if self.focus == Part::Draft {
            super::look::ring(&mut p, form.draft, super::theme::scale::CONTROL, theme);
        }
        p.text(Rect { x: form.draft.x + p.px(10.), ..form.draft }, "Draft", Style::Tab, Align::Start, c.label);
        // The window's switch.
        let track = super::look::switch_at(form.draft.x + form.draft.width - p.px(8.), form.draft.y + form.draft.height / 2, scale);
        super::look::switch(&mut p, track, self.draft, super::look::State::REST.off(!writes), theme);

        if self.focus == Part::Open {
            card::ring(&mut p, form.open, 9., theme);
        }
        let lit = self.ready() && self.hover == Some(Part::Open);
        let face = if self.opening() { 0xff } else if !self.ready() { 0x50 } else if lit { 0xdd } else { 0xff };
        p.fill(form.open, 9., tint(c.label, face));
        let label = self.label();
        let icon = if self.waits() { Icon::Spinner(step) } else { Icon::PullRequest };
        let width = (Style::Heading.wide(label) * scale).ceil() as i32 + 1;
        let whole = self.label() == "Open pull request";
        let keys = if whole { (Style::Heading.wide(key()) * scale).ceil() as i32 + 1 + p.px(8.) } else { 0 };
        let x = form.open.x + (form.open.width - p.px(22.) - width - keys) / 2;
        p.sized(Rect { x, width: p.px(14.), ..form.open }, icon, 14., c.card);
        p.text(Rect { x: x + p.px(22.), width, ..form.open }, label, Style::Heading, Align::Start, c.card);
        if whole {
            let dim = std::array::from_fn(|i| ((u16::from(c.card[i]) * 6 + u16::from(c.label[i]) * 4) / 10) as u8);
            p.text(Rect { x: x + p.px(30.) + width, width: keys, ..form.open }, key(), Style::Heading, Align::Start, dim);
        }
        if let (Some(r), Some((says, wrong))) = (form.note, self.note()) {
            p.text(r, &says, Style::Note, Align::Start, if wrong { theme.status_label("error") } else { c.secondary });
        }
        match self.focus {
            _ if !writes => None,
            Part::Title => Some(title),
            Part::Body => Some(body),
            Part::Draft | Part::Open | Part::Write => None,
        }
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let form = self.form(size, scale);
        let mut out = String::new();
        let focus = |part: Part| if self.focus == part { " focus" } else { "" };
        let one = |editor: &Editor| format!("{} text {}", editor.field.describe(), visible(&editor.field.value.replace('\n', "⏎")));
        let _ = writeln!(out, "request card {}{}", form.card, if self.job.is_some() && !self.opening() { " reading" } else { "" });
        let _ = writeln!(out, "request title {}{}{}", form.words, focus(Part::Title), one(&self.title));
        if let (Some(rect), Some(button)) = (form.write, self.button()) {
            let state = if button.writing { "writing" } else if self.why_not_write().is_some() { "off" } else { "ready" };
            let _ = writeln!(out, "request write {rect}{} {state} by {}", focus(Part::Write), button.by);
        }
        let _ = writeln!(out, "request body {}{}{}", form.body, focus(Part::Body), one(&self.body));
        let _ = writeln!(out, "request repo {} {}", form.repo, visible(&self.way.repo));
        let _ = writeln!(out, "request base {} {}", form.base, self.into());
        let _ = writeln!(out, "request draft {}{} {}", form.draft, focus(Part::Draft), if self.draft { "on" } else { "off" });
        let _ = writeln!(out, "request open {}{} {}{}", form.open, focus(Part::Open), self.label(), if self.ready() { "" } else { " off" });
        if let (Some(rect), Some((says, _))) = (form.note, self.note()) {
            let _ = writeln!(out, "request note {rect} {says}");
        }
        out
    }
}

fn key() -> &'static str {
    if cfg!(target_os = "linux") { "Ctrl ⏎" } else { "⌘⏎" }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn way(branch: &str) -> Way {
        Way { repo: "team/orbit".into(), branch: branch.into(), base: "main".into() }
    }

    fn offer(title: &str, body: &str) -> Answer {
        Answer::Offer(Offer { key: "k".into(), way: way("ms/search"), title: title.into(), body: body.into() })
    }

    fn card(kept: Option<Draft>) -> PullRequest {
        let kept = kept.unwrap_or_default();
        PullRequest {
            connection: Connection::default(),
            id: ID.into(),
            root: "/orbit".into(),
            project: "orbit".into(),
            way: way("ms/search"),
            written: (kept.title.is_some(), kept.body.is_some()),
            title: Editor::title(kept.title.unwrap_or_default()),
            body: Editor::body(kept.body.unwrap_or_default()),
            draft: kept.draft,
            key: None,
            job: None,
            says: None,
            focus: Part::Title,
            hover: None,
            held: None,
            writer: None,
            writing: None,
        }
    }

    #[test]
    fn a_computer_answers_with_a_form_or_with_what_is_open() {
        let form = r#"{"version":1,"key":"k","repo":"team/orbit","branch":"ms/search","head":"0123456789","target":"ms/search","base":"main","title":"Search","body":"- One\n- Two","draft":false}"#;
        assert_eq!(parse(form), Some(offer("Search", "- One\n- Two")));
        let open = r#"{"version":1,"created":false,"pr":{"number":12,"title":"Search","url":"https://github.com/team/orbit/pull/12","state":"draft","checks":"none"}}"#;
        assert!(matches!(parse(open), Some(Answer::Open(pull)) if pull.number == 12));
        for bad in ["{}", "", r#"{"version":2,"key":"k"}"#, r#"{"version":1,"created":true,"pr":{"number":12}}"#] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_is_proposed_fills_only_what_nobody_wrote() {
        let mut ui = card(None);
        assert_eq!((ui.label(), ui.kept()), ("Open pull request", None));
        ui.write("Mine");
        assert!(ui.take(offer("Theirs", "- One\n- Two"), false).is_none());
        assert_eq!((ui.title.field.value.as_str(), ui.body.field.value.as_str()), ("Mine", "- One\n- Two"));
        // It is the same the next time, and what was only proposed is
        // proposed anew.
        let kept = ui.kept().unwrap();
        assert_eq!(kept, Draft { title: Some("Mine".into()), body: None, draft: false });
        let mut ui = card(Some(kept));
        ui.take(offer("Theirs", "- One\n- Two\n- Three"), false);
        assert_eq!((ui.title.field.value.as_str(), ui.body.field.value.as_str()), ("Mine", "- One\n- Two\n- Three"));
        // A title has one line, whatever is pasted into it.
        ui.select_all();
        ui.write("First\r\n second\n");
        assert_eq!(ui.title.field.value, "First second");
        ui.write(&"a".repeat(600));
        assert_eq!((ui.title.field.value.as_str(), ui.says.as_deref()), ("First second", Some("A title holds up to 512 characters.")));
    }

    #[test]
    fn a_failure_keeps_the_words_and_asks_for_the_form_again() {
        let mut ui = card(None);
        ui.take(Answer::Failed("Push this branch first.".into()), false);
        assert_eq!((ui.label(), ui.ready(), ui.note()), ("Try again", true, Some(("Push this branch first.".into(), true))));
        ui.take(offer("Search", "- One"), false);
        assert!(ui.ready() && ui.key.is_some());
        assert_eq!(ui.take(Answer::Failed("No.".into()), true), Some(Err("No.".into())));
        assert_eq!((ui.label(), ui.key.clone(), ui.title.field.value.as_str()), ("Open pull request", None, "Search"));
        // Without a title there is nothing to open.
        ui.key = Some("k".into());
        ui.title = Editor::title("  ".into());
        assert!(!ui.ready());
    }

    #[test]
    fn everything_stays_in_sight_in_the_smallest_window() {
        let mut ui = card(None);
        ui.take(offer("A title that is longer than a small window is wide, so it goes over several lines of it", &"- One more thing it does\n".repeat(30)), false);
        ui.way.repo = "a-team-with-a-long-name/and-a-repository-with-a-longer-one".into();
        for says in [None, Some("It could not be done.".to_owned())] {
            ui.says = says;
            for scale in [1., 2.] {
                for (width, height) in [(320., 240.), (360., 500.), (620., 300.), (1280., 800.), (2000., 1200.)] {
                    let size = ((width * scale) as usize, (height * scale) as usize);
                    let form = ui.form(size, scale);
                    let within = |r: Rect| r.x >= form.card.x && r.y >= form.card.y && r.x + r.width <= form.card.x + form.card.width && r.y + r.height <= form.card.y + form.card.height;
                    assert!(form.card.y >= 0 && form.card.y + form.card.height <= size.1 as i32, "{width}×{height}");
                    let parts = [form.title, form.body, form.repo, form.base, form.draft, form.open];
                    assert!(parts.into_iter().chain(form.note).all(within), "{width}×{height}: {}", ui.describe(size, scale));
                    for (at, part) in parts.iter().enumerate() {
                        for other in &parts[at + 1..] {
                            let apart = part.x + part.width <= other.x || other.x + other.width <= part.x || part.y + part.height <= other.y || other.y + other.height <= part.y;
                            assert!(apart, "{width}×{height}: {}", ui.describe(size, scale));
                        }
                    }
                    assert!(form.body.height >= (LEAST * scale) as i32, "{width}×{height}");
                }
            }
        }
    }
}
