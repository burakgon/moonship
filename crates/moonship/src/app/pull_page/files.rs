//! The Files tab as the one-page diff (0.31, drawing `10d-pulls.html` 1,
//! points 7 to 9): the diff page of the window given the pull request's
//! patches as GitHub prints them (`pull-diff`), whole or of one commit, with
//! the Viewed ticks kept on GitHub and "Changed since you viewed it". Under
//! a line stand its review threads, and the field a "+" opens: "Add to
//! Review" puts the comment in the pending review, "Comment Now" sends it
//! alone. Read from GitHub's own Files changed and T3 Code's diff panel.
//! The diff has no head of its own: the tab's "…" › View holds its ways,
//! and ⌘F opens its find under the tab's head.
use super::{Done, Outcome, PullPage, Sent, Spot, Tab, tab};
use crate::app::{
    card::{Paint, tint},
    changes::{Changes, Chosen, Diff, Filler, Gap, Given, Home, Offer, Outcome as Seen, Viewed, Who},
    glyphs::Style,
    look,
    multiline::{Editor, wrap},
    projects::request,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_keys,
    theme::Theme,
    voice::fields::{self, Hears, Took},
};
use crate::chat::js::J;
use crate::projects::pulls::LINE_MOVED;
use crate::review::{Call, File};
use desktop::window::{Event, KeyKind, MouseKind, View, modifiers};
use std::{cell::{Cell, RefCell}, fmt::Write as _, rc::Rc};

/// The gap of the field a "+" opened.
const FIELD: u64 = u64::MAX - 1;
/// What the field says where the line it is about left the diff.
const GONE: &str = "This line is gone. Press + on another.";
/// And where new commits came before its words went.
const MOVED: &str = "New commits came. Still this line?";
/// The room a thread's or the field's card takes, at most, in points.
const CARD: f64 = 560.;
const LINE: f64 = 20.;

/// What the page and the gaps under its lines share: the threads to show,
/// the field being written, and what it asked to send.
/// A thread under its line: its file, its line, whether that is counted
/// before the change, and who said what, and how long ago.
type Thread = (String, u32, bool, Vec<(String, String, String)>);

#[derive(Default)]
pub(super) struct Shared {
    threads: Vec<Thread>,
    field: Option<Field>,
    /// Where the field was drawn last, for its keys.
    field_at: Cell<Rect>,
    hover: Cell<u8>,
    /// Which of its buttons the press on its way began on: one that began
    /// elsewhere, as a choice of lines does, and ends over a button is no
    /// press of it.
    pressed: u8,
    /// What the field asked to send, until the page sends it.
    sent: Option<Line>,
    sending: bool,
    says: Option<String>,
}

impl Shared {
    /// Whether a comment written on a line is not sent.
    pub(super) fn unsent(&self) -> bool {
        !self.sending && self.field.as_ref().is_some_and(|field| !field.editor.field.value.trim().is_empty())
    }
}

pub(super) struct Field {
    path: String,
    /// The line of the diff it stands under, and its number in the file.
    after: u32,
    line: u32,
    old: bool,
    /// The line went from the diff: the words wait for one pressed.
    lost: bool,
    editor: Editor,
}

impl Field {
    /// Goes along with its line from the diff shown before to `diff`.
    fn follow(&mut self, before: Option<&Diff>, diff: &Diff) {
        let at = before.filter(|_| !self.lost).and_then(|before| diff.moved(before, self.after as usize, self.after as usize));
        let number = at.and_then(|at| if self.old { diff.lines[at].old } else { diff.lines[at].new });
        match (at, number) {
            (Some(at), Some(number)) => (self.after, self.line) = (at as u32, number),
            _ => (self.after, self.lost) = (self.after.min((diff.lines.len() as u32).saturating_sub(1)), true),
        }
    }
}

pub(super) struct Line {
    path: String,
    line: u32,
    old: bool,
    now: bool,
    text: String,
}

/// A way of the diff in "…" › View: its title, whether it is on, its key,
/// and the word the page's menu picks it by.
pub struct ViewItem {
    pub title: String,
    pub ticked: Option<bool>,
    pub key: Option<(&'static str, usize)>,
    pub word: String,
}

/// The diff's ways "…" › View offers, in its groups.
const VIEW: [&[(&str, Offer)]; 4] = [
    &[("split", Offer::Split), ("wrap", Offer::Wrap)],
    &[("expand", Offer::ExpandAll), ("collapse", Offer::CollapseAll)],
    &[("next", Offer::NextChange), ("previous", Offer::PreviousChange), ("find", Offer::Find)],
    &[("list", Offer::FileList)],
];

/// The diff page of the Files tab, and what it is of.
pub(super) struct FilesView {
    pub page: Changes,
    /// The commit it shows, or the whole pull request.
    pub of: Option<String>,
    pub head: String,
    /// The ticks it was given, to give it GitHub's again when they change.
    ticks: Vec<(String, String)>,
}

/// The gaps the page lays out under lines: the threads, and the field.
struct Comments(Rc<RefCell<Shared>>);

/// The lines a text takes in a card of `CARD` points.
fn rows(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        for range in wrap(line, CARD - 40., |s| Style::Message.wide(s)) {
            out.push(line.get(range).unwrap_or_default().to_owned());
        }
    }
    out.truncate(12);
    out
}

fn thread_height(comments: &[(String, String, String)]) -> f64 {
    comments.iter().map(|(_, _, body)| 24. + LINE * rows(body).len().max(1) as f64).sum::<f64>() + 20.
}

/// The field's parts in its gap: the card, the words, Cancel, Comment Now
/// and Add to Review.
fn field_parts(at: Rect, scale: f64) -> [Rect; 5] {
    let px = |n: f64| (n * scale).round() as i32;
    let left = px(56.);
    let card = Rect { x: at.x + left, y: at.y + px(6.), width: (at.width - left - px(16.)).min(px(CARD)).max(px(160.)), height: at.height - px(12.) };
    // The editor keeps its own inset, so its words start 12 points in and
    // two lines show above the buttons.
    let words = Rect { x: card.x + px(1.), y: card.y + px(2.), width: card.width - px(2.), height: card.height - px(44.) };
    let y = card.y + card.height - px(38.);
    let add_w = look::button_wide("Add to Review", false, scale);
    let now_w = look::button_wide("Comment Now", false, scale);
    let cancel_w = look::button_wide("Cancel", false, scale);
    let add = Rect { x: card.x + card.width - px(8.) - add_w, y, width: add_w, height: px(30.) };
    let now = Rect { x: add.x - px(8.) - now_w, width: now_w, ..add };
    let cancel = Rect { x: now.x - px(8.) - cancel_w, width: cancel_w, ..add };
    [card, words, cancel, now, add]
}

impl Filler for Comments {
    fn gaps(&self, file: &File, diff: &Diff) -> Vec<Gap> {
        let shared = self.0.borrow();
        let mut gaps: Vec<Gap> = shared
            .threads
            .iter()
            .enumerate()
            .filter(|(_, (path, ..))| *path == file.path)
            .filter_map(|(k, (_, line, old, comments))| {
                let after = diff.at_number(*line, *old)?;
                Some(Gap { key: k as u64, who: Who::Filler, after: after as u32, height: thread_height(comments) })
            })
            .collect();
        if let Some(field) = shared.field.as_ref().filter(|field| field.path == file.path) {
            gaps.push(Gap { key: FIELD, who: Who::Filler, after: field.after, height: 102. });
        }
        gaps
    }

    fn open(&mut self, chosen: Chosen) {
        let mut shared = self.0.borrow_mut();
        // Words being written for another line stay theirs, unless that line
        // is gone: they go to the one chosen now.
        if shared.field.as_ref().is_some_and(|field| !field.lost && !field.editor.field.value.trim().is_empty()) || shared.sending {
            return;
        }
        let editor = shared.field.take().filter(|field| field.lost).map_or_else(|| Editor::commit(String::new()), |field| field.editor);
        shared.field = Some(Field { path: chosen.path, after: chosen.at, line: chosen.number, old: chosen.old, lost: false, editor });
        shared.says = None;
    }

    fn settle(&mut self, file: &File, before: Option<&Diff>, diff: &Diff) {
        if let Some(field) = self.0.borrow_mut().field.as_mut().filter(|field| field.path == file.path) {
            field.follow(before, diff);
        }
    }

    fn draw(&self, key: u64, at: Rect, clip: Rect, scale: f64, theme: &Theme, keys: bool, marks: &mut Vec<Mark<'static>>, words: Option<&mut String>) -> Option<Rect> {
        let shared = self.0.borrow();
        let c = theme.chrome;
        let px = |n: f64| (n * scale).round() as i32;
        let mut p = Paint { marks, scale };
        p.marks.push(Mark::Clip(Some(clip)));
        let mut caret = None;
        let mut said = String::new();
        if key == FIELD {
            let Some(field) = &shared.field else { return None };
            shared.field_at.set(at);
            let [card, text, cancel, now, add] = field_parts(at, scale);
            look::surface(&mut p, card, 8., theme.plane(2), false, theme);
            look::edge(&mut p, card, 8., tint(theme.accent(), 0x90));
            let at_caret = field.editor.draw_focused(&mut p, text, theme, "Leave a comment on this line", keys);
            if keys {
                caret = Some(at_caret);
            }
            let side = if field.old { " · before the change" } else { "" };
            let note = match &shared.says {
                _ if field.lost => GONE.to_owned(),
                Some(says) => says.clone(),
                None if shared.sending => "Sending…".to_owned(),
                None => format!("Line {}{side}", field.line),
            };
            let note_r = Rect { x: card.x + px(12.), y: add.y, width: cancel.x - card.x - px(18.), height: add.height };
            p.text(note_r, &note, Style::Note, Align::Start, if shared.says.is_some() || field.lost { theme.danger() } else { c.tertiary });
            let ready = field.editor.begun() && !shared.sending && !field.lost;
            let hover = shared.hover.get();
            look::button(&mut p, cancel, "Cancel", None, look::Kind::Quiet, look::State::hover(hover == 1 && !shared.sending).off(shared.sending), theme);
            look::button(&mut p, now, "Comment Now", None, look::Kind::Plain, look::State::hover(hover == 2 && ready).off(!ready), theme);
            // ⌘Return adds it to the review: the blue one.
            look::button(&mut p, add, "Add to Review", None, look::Kind::Main, look::State::hover(hover == 3 && ready).off(!ready), theme);
            let _ = writeln!(said, "pr-files field {text} {}:{} text {}", field.path, field.line, field.editor.field.value.replace('\n', "⏎"));
            let _ = writeln!(said, "pr-files note {note_r} {note}");
            let _ = writeln!(said, "pr-files cancel {cancel} Cancel{}", if shared.sending { " off" } else { "" });
            let _ = writeln!(said, "pr-files now {now} Comment Now{}", if ready { "" } else { " off" });
            let _ = writeln!(said, "pr-files add {add} Add to Review{}", if ready { "" } else { " off" });
        } else if let Some((path, line, old, comments)) = shared.threads.get(key as usize) {
            let left = px(56.);
            let card = Rect { x: at.x + left, y: at.y + px(6.), width: (at.width - left - px(16.)).min(px(CARD)).max(px(160.)), height: at.height - px(12.) };
            look::surface(&mut p, card, 8., theme.plane(1), false, theme);
            look::edge(&mut p, card, 8., theme.edge());
            let mut y = card.y + px(8.);
            for (who, when, body) in comments {
                let name = Rect { x: card.x + px(12.), y, width: card.width - px(24.), height: px(20.) };
                p.text(name, who, Style::Tab, Align::Start, c.label);
                let after = (Style::Tab.wide(who) * scale).ceil() as i32 + px(6.);
                p.text(Rect { x: name.x + after, width: (name.width - after).max(0), ..name }, when, Style::Note, Align::Start, c.tertiary);
                y += px(24.);
                for row in rows(body) {
                    p.text(Rect { x: card.x + px(12.), y, width: card.width - px(24.), height: px(LINE) }, &row, Style::Message, Align::Start, c.secondary);
                    y += px(LINE);
                }
            }
            let _ = writeln!(said, "pr-files thread {card} {path}:{line}{} {}", if *old { " old" } else { "" }, comments.iter().map(|(who, ..)| who.as_str()).collect::<Vec<_>>().join(","));
        }
        p.marks.push(Mark::Clip(None));
        if let Some(words) = words {
            words.push_str(&said);
        }
        caret
    }

    fn input(&mut self, view: View, key: u64, at: Rect, event: &Event, scale: f64) -> Option<Seen> {
        let mut shared = self.0.borrow_mut();
        let at = if key == FIELD || key == u64::MAX { if at.width > 0 { at } else { shared.field_at.get() } } else { return Some(Seen::Stay) };
        let [_, text, cancel, now, add] = field_parts(at, scale);
        let sending = shared.sending;
        let Some(field) = shared.field.as_mut() else { return Some(Seen::Stay) };
        let ready = field.editor.begun() && !sending && !field.lost;
        let mut send = None;
        match &*text_keys::made(event) {
            Event::Mouse(mouse) => {
                if field.editor.mouse(mouse, text, scale) {
                    return Some(Seen::Stay);
                }
                let over = [(1, cancel), (2, now), (3, add)].into_iter().find(|(_, r)| r.contains(mouse.x, mouse.y)).map_or(0, |(n, _)| n);
                match mouse.kind {
                    MouseKind::Moved => shared.hover.set(over),
                    MouseKind::Down if mouse.button == 0 => shared.pressed = over,
                    MouseKind::Up if mouse.button == 0 => match over {
                        _ if std::mem::take(&mut shared.pressed) != over => {}
                        // What is on its way is not called back: refused, it
                        // is there to be sent again.
                        1 if sending => {}
                        1 => shared.field = None,
                        2 if ready => send = Some(true),
                        3 if ready => send = Some(false),
                        _ => {}
                    },
                    _ => {}
                }
            }
            Event::Key(k) if k.kind == Some(KeyKind::Down) && !k.composing => {
                let primary = k.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && k.modifiers & modifiers::CONTROL != 0;
                match k.code {
                    // Esc puts an empty field away; written words stay.
                    0x35 if field.editor.field.value.trim().is_empty() => shared.field = None,
                    0x35 => {}
                    0x24 | 0x4c if primary && ready => send = Some(k.modifiers & modifiers::SHIFT != 0),
                    _ => {
                        let before = field.editor.field.value.clone();
                        field.editor.key(view, k, text, scale);
                        if field.editor.field.value != before {
                            shared.says = None;
                        }
                    }
                }
            }
            Event::Text(words) | Event::Paste(words) => {
                field.editor.insert(words);
            }
            Event::Marked { text, selected } => {
                field.editor.field.composing.clone_from(text);
                field.editor.field.composing_cursor = *selected;
            }
            Event::Copy => {
                if let Some(words) = field.editor.field.selected_text() {
                    let _ = view.set_pasteboard_text(words);
                }
            }
            _ => {}
        }
        // What is being said into it stands there first.
        let waits = |now: bool| shared.field.as_ref().is_some_and(|field| fields::first(&field.editor, if now { modifiers::SHIFT } else { 0 }));
        send = send.filter(|now| !waits(*now));
        if let (Some(now), Some(field)) = (send, shared.field.as_ref()) {
            let line = Line { path: field.path.clone(), line: field.line, old: field.old, now, text: field.editor.field.value.trim().to_owned() };
            shared.sent = Some(line);
        }
        Some(Seen::Stay)
    }

    fn typing(&self) -> bool {
        self.0.borrow().field.is_some()
    }
}

impl PullPage {
    /// Reads the diff the tab shows where it has none, or one of another
    /// commit or head; gives the gaps the threads as the page has them now.
    pub(super) fn tend_files(&mut self, view: View) {
        let Some(page) = &self.page else { return };
        {
            let mut shared = self.shared.borrow_mut();
            let threads: Vec<Thread> = page
                .open_threads()
                .filter(|thread| !thread.outdated)
                .filter_map(|thread| Some((thread.path.clone(), u32::try_from(thread.line).ok()?, thread.old, thread.comments.iter().map(|c| (c.author.clone(), super::tab::age_of(super::now(), c.at), c.body.clone())).collect())))
                .collect();
            // One that came, went or grew has the lines laid out again.
            let alike = |(a, b): (&Thread, &Thread)| (&a.0, a.1, a.2) == (&b.0, b.1, b.2) && a.3.iter().map(|said| &said.2).eq(b.3.iter().map(|said| &said.2));
            if (threads.len() != shared.threads.len() || !threads.iter().zip(&shared.threads).all(alike))
                && let Some(files) = &mut self.files
            {
                files.page.filled_anew();
            }
            shared.threads = threads;
        }
        // GitHub's ticks, once they change.
        if let (Some(files), Some(more)) = (&mut self.files, &self.more)
            && files.of.is_none()
        {
            let ticks: Vec<(String, String)> = more.files.iter().map(|f| (f.path.clone(), f.viewed.clone())).collect();
            if ticks != files.ticks {
                for (path, viewed) in &ticks {
                    files.page.set_viewed(path, viewed == "viewed");
                }
                files.ticks = ticks;
            }
        }
        if self.tab != Tab::Files || self.files_reading {
            return;
        }
        if self.files_want.is_none()
            && self.files.as_ref().is_none_or(|files| files.of.is_some())
            && let Some(mut all) = self.files_all.take()
        {
            all.page.filled_anew();
            self.files = Some(all);
        }
        let head = page.head.clone();
        let current = self.files.as_ref().is_some_and(|files| files.head == head && files.of == self.files_want);
        let refused = self.files_failed.as_ref().is_some_and(|(of, at_head, _)| *of == self.files_want && *at_head == head);
        if current || refused {
            return;
        }
        let number = self.number.to_string();
        let commit = self.files_want.clone();
        if self.work(view, move |connection, id| {
            let mut args = vec!["pull-diff", id, number.as_str()];
            if let Some(commit) = &commit {
                args.push(commit);
            }
            let text = request(connection, &args).map_err(|why| if why == crate::projects::UNKNOWN { tab::OLDER.to_owned() } else { super::failed(why) }).and_then(|body| {
                J::parse(&body).and_then(|j| j.str("diff").map(str::to_owned)).ok_or_else(|| tab::OLDER.to_owned())
            });
            Done::Diff(commit, head, text)
        }) {
            self.files_reading = true;
        }
    }

    /// What the computer gave of the diff.
    pub(super) fn take_diff(&mut self, of: Option<String>, head: String, answer: Result<String, String>) {
        self.files_reading = false;
        match answer {
            Ok(text) => {
                self.files_failed = None;
                let viewed = self.more.as_ref().filter(|_| of.is_none()).map(|more| Viewed {
                    files: more.files.iter().filter(|f| f.viewed == "viewed").map(|f| f.path.clone()).collect(),
                    changed_since: more.files.iter().filter(|f| f.viewed == "changed").map(|f| f.path.clone()).collect(),
                });
                let ticks = self.more.as_ref().filter(|_| of.is_none()).map(|more| more.files.iter().map(|f| (f.path.clone(), f.viewed.clone())).collect()).unwrap_or_default();
                let title = match &of {
                    Some(oid) => {
                        let title = self.more.as_ref().and_then(|m| m.commits.iter().find(|c| c.oid == *oid)).map(|c| c.title.clone()).unwrap_or_default();
                        format!("{} {title}", oid.get(..7).unwrap_or(oid))
                    }
                    None => "All commits".to_owned(),
                };
                let patches = crate::app::changes::split(&text);
                // A line's comment whose file went with the new commits
                // waits over what is there now, in sight, for another line.
                let mut waits = None;
                if let Some(field) = self.shared.borrow_mut().field.as_mut().filter(|field| of.is_none() && !patches.iter().any(|patch| patch.file.path == field.path)) {
                    (field.lost, field.after) = (true, 0);
                    field.path = patches.first().map(|patch| patch.file.path.clone()).unwrap_or_default();
                    waits = Some(field.path.clone());
                }
                let same = match self.files.take() {
                    Some(files) if files.of == of => Some(files),
                    Some(files) if files.of.is_none() => {
                        self.files_all = Some(files);
                        None
                    }
                    _ if of.is_none() => self.files_all.take(),
                    _ => None,
                };
                self.files = Some(match same {
                    // New commits: the same page, where it was.
                    Some(mut files) => {
                        files.page.give_again(title, patches, viewed);
                        if let Some(path) = waits {
                            files.page.show_line(&path, 0);
                        }
                        FilesView { head, ticks, ..files }
                    }
                    None => {
                        let home = Home { terminal: 0, workspace: self.id.clone(), of: self.id.clone(), name: None, short: String::new(), folder: String::new(), call: Call::workspace(&self.id).unwrap_or_else(|| Call::list(0, "")) };
                        // Comments are on lines as all commits leave them,
                        // which are others in one commit's diff.
                        let filler = of.is_none().then(|| Box::new(Comments(self.shared.clone())) as Box<dyn Filler>);
                        let given = Given { title, patches, viewed, comments: of.is_none(), filler };
                        FilesView { page: Changes::given(home, self.connection.clone(), given), of, head, ticks }
                    }
                });
            }
            Err(reason) => self.files_failed = Some((of, head, reason)),
        }
    }

    /// The body's room under the tabs, where the diff stands.
    pub(super) fn files_room(&self, room: Rect, scale: f64) -> Option<Rect> {
        self.files_room_shown().then(|| self.body_of(room, scale))
    }

    /// Whether the Files tab shows the diff now.
    pub(super) fn files_room_shown(&self) -> bool {
        self.tab == Tab::Files && self.files.is_some() && self.page.is_some()
    }

    /// The diff's ways, as the "…" › View menu offers them while Files
    /// shows it: in its order, a rule between groups.
    pub fn view_items(&self) -> Vec<Option<ViewItem>> {
        let Some(files) = self.files.as_ref().filter(|_| self.files_room_shown()) else { return Vec::new() };
        let offers = files.page.offers();
        let mut items = Vec::new();
        for group in VIEW {
            items.push(None);
            for (word, want) in group {
                let Some(offered) = offers.iter().find(|offered| offered.offer == *want) else { continue };
                items.push(Some(ViewItem { title: offered.title.clone(), ticked: offered.ticked, key: offered.key, word: format!("view:{word}") }));
            }
        }
        items.remove(0);
        items
    }

    /// One of the diff's ways, chosen in "…" › View.
    pub(super) fn take_view(&mut self, view: View, way: &str) {
        let Some(offer) = VIEW.iter().flat_map(|group| group.iter()).find(|(word, _)| *word == way).map(|(_, offer)| *offer) else { return };
        if let Some(files) = self.files.as_mut().filter(|_| self.tab == Tab::Files) {
            let _ = files.page.take_offer(view, offer);
        }
    }

    /// A command of the document in front, for the diff: Find and its
    /// next and previous, the changes, scrolling. True where it took it.
    pub fn files_command(&mut self, view: View, event: &Event, room: Rect, scale: f64, theme: &Theme) -> bool {
        let Some(body) = self.files_room(room, scale) else { return false };
        if self.review.is_some() {
            return false;
        }
        let Some(files) = &mut self.files else { return false };
        // The keys go to the diff: no field of the page keeps them.
        self.focus = None;
        let _ = files.page.input(view, event, body, scale, theme);
        view.request_frame();
        true
    }

    /// Whether text of the page has the keyboard: a field of its own, or one
    /// of the Files tab's diff.
    pub fn text_has_keys(&self) -> bool {
        self.typing() || self.diff_has_keys() && self.files.as_ref().is_some_and(|files| files.page.typing())
    }

    /// Whether keys go to the Files tab's diff.
    fn diff_has_keys(&self) -> bool {
        self.tab == Tab::Files && self.focus.is_none() && self.review.is_none()
    }

    /// The fields of the Files tab, as [`Hears::each`] shows them: the comment
    /// on a line, and the note on lines for an agent.
    pub(super) fn each_of_files(&mut self, take: &mut dyn FnMut(&mut Editor, bool) -> Took) -> bool {
        let keys = self.diff_has_keys();
        if let Some(field) = self.shared.borrow_mut().field.as_mut() {
            match take(&mut field.editor, keys) {
                Took::No => {}
                took => {
                    if took == Took::Keys {
                        self.focus = None;
                    }
                    return true;
                }
            }
        }
        let Some(files) = &mut self.files else { return false };
        files.page.each(&mut |editor, has| take(editor, has && keys))
    }

    /// Selects all of the comment being written on a line of the diff, which
    /// has the keys before all else there: whether there is one.
    pub(super) fn select_line_comment(&mut self) -> bool {
        let mut shared = self.shared.borrow_mut();
        let Some(field) = shared.field.as_mut().filter(|_| self.diff_has_keys()) else { return false };
        field.editor.select_all();
        true
    }

    /// Where the notes of the Files tab's diff are kept: of the whole pull
    /// request, or of the commit it shows.
    pub fn files_notes_store(&self) -> Option<std::path::PathBuf> {
        self.files.as_ref()?.page.notes_store()
    }

    /// Goes to the lines of a note on what the Files tab shows.
    pub fn go_to_note(&mut self, view: View, note: &crate::app::line_notes::Note) {
        if let Some(files) = &mut self.files {
            files.page.go_to(view, note.path(), Some(note.span().0));
        }
    }

    /// What the diff's head says of its notes, as the window reads them in
    /// the store: their list, and Send while some wait.
    pub fn tell_files_notes(&mut self, shown: crate::app::line_notes::head::Shown) {
        if let Some(files) = &mut self.files {
            files.page.notes_head = shown;
        }
    }

    /// Draws the diff under the tabs: before the page's own head, so that
    /// Review's card stands over it. Gives back where a comment on a line of
    /// it is written.
    pub fn draw_files(&mut self, view: View, room: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'static>>) -> Option<Rect> {
        let body = self.files_room(room, scale)?;
        let keys = self.keys.get() && self.focus.is_none() && self.review.is_none();
        Paint { marks: &mut *marks, scale }.fill(body, 0., tint(theme.background, 0xff));
        let files = self.files.as_mut()?;
        // The lines of a thread that was pressed, once all commits are here.
        if files.of.is_none() && let Some((path, line, old)) = self.files_at.take() {
            files.page.show_number(&path, line, old);
        }
        // Its notes are kept in the store of notes, as a diff's are (0.31):
        // what changed here goes there, and back.
        files.page.keep_notes();
        files.page.draw(view, body, scale, theme, keys, marks)
    }

    /// The diff's lines for the window's seam.
    pub(super) fn describe_files(&self, room: Rect, scale: f64, theme: &Theme) -> String {
        match (self.files_room(room, scale), &self.files) {
            (Some(body), Some(files)) => files.page.describe(body, scale, theme),
            _ => String::new(),
        }
    }

    /// An event for the diff, where it is one: what the window is to do,
    /// where the diff took it.
    pub(super) fn files_input(&mut self, view: View, event: &Event, room: Rect, scale: f64, theme: &Theme) -> Option<Outcome> {
        let body = self.files_room(room, scale)?;
        let keys = self.focus.is_none() && self.review.is_none();
        let take = match event {
            Event::Mouse(m) => body.contains(m.x, m.y) && self.review.is_none(),
            Event::Scroll(s) => body.contains(s.x, s.y),
            // Esc puts the head's question away first.
            Event::Key(key) if key.code == 0x35 && self.armed.is_some() => false,
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Copy => keys,
            _ => false,
        };
        if !take {
            return None;
        }
        // Each press begins anew, wherever the one before it ended.
        if matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down) {
            let mut shared = self.shared.borrow_mut();
            shared.pressed = 0;
            if let Some(field) = &mut shared.field {
                field.editor.field.dragging = false;
            }
        }
        let seen = self.files.as_mut()?.page.input(view, event, body, scale, theme);
        Some(self.seen(view, seen))
    }

    /// What a right press on the diff offered, chosen by its place there.
    pub(super) fn take_pressed(&mut self, view: View, at: &str) -> Outcome {
        let (Some(files), Ok(at)) = (self.files.as_mut().filter(|_| self.tab == Tab::Files), at.parse()) else { return Outcome::Stay };
        let seen = files.page.take_offer(view, Offer::Pressed(at));
        self.seen(view, seen)
    }

    /// Does what the diff asked, or has the window do it.
    fn seen(&mut self, view: View, seen: Seen) -> Outcome {
        let mut outcome = Outcome::Stay;
        match seen {
            Seen::Viewed { path, viewed } => {
                if let Some(n) = self.more.as_ref().and_then(|m| m.files.iter().position(|f| f.path == path)) {
                    if let Some(file) = self.more.as_mut().and_then(|m| m.files.get_mut(n)) {
                        file.viewed = if viewed { "viewed" } else { "unviewed" }.into();
                    }
                    self.act(view, Spot::Viewed(n), vec!["viewed".into(), path, if viewed { "on" } else { "off" }.into()]);
                }
            }
            // Lines asked of an agent go to the workspace's, as the tab's
            // own asks do; its notes, sent, go to it with the notes.
            Seen::Ask(text, false) => outcome = Outcome::Ask(text),
            Seen::Ask(_, true) => outcome = Outcome::Notes(crate::app::line_notes::head::Press::Send),
            Seen::Notes(press) => outcome = Outcome::Notes(press),
            // Its head has a "…" only where it has no room for the notes.
            Seen::Menu(under) => outcome = Outcome::Notes(crate::app::line_notes::head::Press::List(under)),
            Seen::Offers(name, offers) => outcome = Outcome::Offers(name, offers),
            _ => {}
        }
        // What the field asked to send goes now.
        let sent = self.shared.borrow_mut().sent.take();
        if let Some(line) = sent {
            self.shared.borrow_mut().sending = true;
            let head = self.files.as_ref().map(|files| files.head.clone()).unwrap_or_default();
            let words = vec!["line".into(), line.path, line.line.to_string(), if line.old { "left" } else { "right" }.into(), if line.now { "now" } else { "add" }.into(), line.text.clone(), head];
            self.act_sending(view, Spot::LineComment, words, Sent::Line(line.text));
        }
        view.request_frame();
        outcome
    }

    /// What became of a comment on a line: sent, its field goes; refused,
    /// it stays with why.
    pub(super) fn line_sent(&mut self, text: Option<&str>, failed: Option<String>) {
        let mut shared = self.shared.borrow_mut();
        shared.sending = false;
        match (text, failed) {
            (_, Some(why)) => shared.says = Some(if why == LINE_MOVED { MOVED.to_owned() } else { why }),
            // Words written on since stay for another.
            (Some(text), None) if shared.field.as_mut().is_some_and(|field| super::sent_from(&mut field.editor, text)) => shared.field = None,
            _ => {}
        }
    }

    /// The lines a thread is about, in the changes of the whole pull request.
    pub(super) fn show_place(&mut self, view: View, at: usize) {
        let Some(thread) = self.page.as_ref().and_then(|page| page.threads.get(at)) else { return };
        self.files_at = u32::try_from(thread.line).ok().map(|line| (thread.path.clone(), line, thread.old));
        self.show_commit(view, None);
    }

    /// Commits' "Show its changes", and the whole pull request again.
    pub(super) fn show_commit(&mut self, view: View, oid: Option<String>) {
        self.files_want = oid;
        self.tab = Tab::Files;
        self.chosen = true;
        self.tend_files(view);
    }
}
