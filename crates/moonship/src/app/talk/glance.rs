//! A file an agent names, pressed: it opens over the chat (0.53), with the
//! line that was asked for in sight, and Esc gives the chat back. It is only
//! looked at: Files has the same file to write in, at a press with the key
//! held that opens elsewhere, and in the head here. The panel and the tabs
//! keep what they show. Words that are typed go on in the chat's field, as
//! over a picture shown large.

use super::chips::{Fill, Quote};
use super::looking;
use super::named::{Found, look_at};
use super::view::{Frame, Talk, Want};
use crate::app::{
    card::{Paint, tint},
    files::{Files, Outcome, Recent},
    glyphs::Style,
    lens::Zoom,
    menus::Command,
    renderer::Align,
    sidebar::Rect,
    text_keys,
    theme::Theme,
};
use desktop::window::{Event, Key, KeyKind, MouseKind, View, modifiers};
use std::fmt::Write as _;

const ESCAPE: u16 = 0x35;
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const TAB: u16 = 0x30;
const BACK: u16 = 0x33;
const DELETE: u16 = 0x75;
/// How high the line is that says the agent asks something, in points.
const ASKS: f64 = 30.;
/// How much of a file is read out from the line in sight.
const READ_OUT: usize = 2000;

/// A file to be looked at over a chat, as the window found where it is.
pub struct Looked {
    pub file: Box<Files>,
    /// The way to it as Files is asked for it, and the line.
    pub path: String,
    pub line: usize,
    /// The way from the chat's folder to the one it is read in, where that is
    /// another one: a quote names the file by it.
    pub way: String,
}

pub(super) struct Glance {
    of: Looked,
    /// A link in it led on to another file.
    onward: bool,
    /// Nothing was pressed in it yet: the second press of a double click on
    /// its name is not for it.
    fresh: bool,
    /// What it opens is none of the files Search has opened last.
    recent: Recent,
    /// The colours it was drawn in last.
    theme: Option<Theme>,
    /// The line that leads back to a question.
    asks: Option<Rect>,
}

impl Glance {
    fn stands(&self) -> bool {
        self.of.file.path().is_some()
    }
}

/// What a press on its head does, for what reads the window out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Close,
    Files,
}

/// Whether what a command does is for the file over the chat, or for
/// nothing while that is there.
fn takes(command: Command) -> Option<bool> {
    use Command::*;
    match command {
        Find | UseSelectionForFind | FindNext | FindPrevious | FindAndReplace | GoToLine | GoToSymbol | WordWrap | BlameLine | SelectAll | PageUp | PageDown | ScrollToTop
        | ScrollToBottom | NextChange | PreviousChange => Some(true),
        // What these would show or change is under it.
        PreviousMessage | NextMessage | AboutConversation | ChooseModel | LessEffort | MoreEffort | ChooseAccess | NextAccess | AddNote => Some(false),
        _ => None,
    }
}

impl Talk {
    /// The file the window found: it opens over the chat once it is here.
    pub(super) fn put_glance(&mut self, of: Looked) {
        self.end_selecting();
        self.glance = Some(Glance { of, onward: false, fresh: true, recent: Recent::default(), theme: None, asks: None });
    }

    /// Whether a file stands over the chat.
    pub(super) fn glance_stands(&self) -> bool {
        self.glance.as_ref().is_some_and(Glance::stands)
    }

    /// Whether anything stands in the chat's place: a picture shown large or
    /// marked up, or a file.
    pub(super) fn covered(&self) -> bool {
        self.looking.is_some() || self.marking.is_some() || self.glance_stands()
    }

    /// What came for it. Whether the chat is to be drawn again.
    pub(super) fn glance_goes_on(&mut self, view: View, visible: bool) -> bool {
        let Some(g) = &mut self.glance else { return false };
        let stood = g.stands();
        // What it says of itself is said again by its own head.
        let _ = g.of.file.wake(view, &mut g.recent);
        if visible {
            g.of.file.watch(view, true);
            g.of.file.glance_keeps_up(view);
        }
        if g.stands() {
            return !stood;
        }
        let Some(why) = g.of.file.did_not_come() else { return false };
        let path = g.of.path.clone();
        self.glance = None;
        self.did_not_open(&path, why);
        true
    }

    /// A folder the agent named shows in its own, and of anything else it is
    /// said why it did not open.
    fn did_not_open(&mut self, path: &str, why: String) {
        let (whole, _) = self.file_named(path);
        if !self.route.remote() && matches!(look_at(&whole), Found::Folder) {
            return self.wants.push(Want::Show(whole));
        }
        self.composer.warning = Some(why);
    }

    /// Where it is drawn: all the chat has, but for the line that says the
    /// agent asks something.
    fn glance_places(&self, frame: &Frame) -> (Rect, Option<Rect>) {
        if !self.glance_stands() || self.open_ask().is_none() {
            return (if self.glance_stands() { frame.area } else { frame.feed }, None);
        }
        let high = ((ASKS * frame.scale).round() as i32).min(frame.area.height / 3);
        let area = Rect { height: frame.area.height - high, ..frame.area };
        (area, Some(Rect { y: area.y + area.height, height: high, ..area }))
    }

    /// Draws the file in the chat's place.
    pub(super) fn paint_glance(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) {
        let (area, foot) = self.glance_places(frame);
        let agent = self.conv.agent_name().to_owned();
        let Some(g) = &mut self.glance else { return };
        (g.theme, g.asks) = (Some(*t), foot);
        self.caret = g.of.file.glance_draw(area, frame.scale, t, p.marks);
        self.cards_place = None;
        if let Some(foot) = foot {
            p.fill(foot, 0., tint(t.background, 0xff));
            p.fill(Rect { height: 1, ..foot }, 0., t.chrome.rule);
            let line = Rect { x: foot.x + p.px(16.), width: (foot.width - p.px(32.)).max(0), ..foot };
            p.text(line, &format!("{agent} asks you something in the chat."), Style::Note, Align::Start, t.chrome.status[2]);
        }
    }

    /// Draws the small card of one on its way, over the chat's foot.
    pub(super) fn paint_coming(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) {
        if self.glance.is_none() || self.glance_stands() {
            return;
        }
        let (frame, _size) = &frame.usual();
        let area = self.glance_places(frame).0;
        if let Some(g) = &mut self.glance {
            g.theme = Some(*t);
            g.of.file.glance_draw(area, frame.scale, t, p.marks);
        }
    }

    /// Takes an event that is for the file, before the chat and what stands
    /// beside it do. Whether it was.
    pub(super) fn glance_input(&mut self, view: View, frame: &Frame, event: &Event) -> bool {
        let Some(g) = &self.glance else { return false };
        let stands = g.stands();
        let (frame, _size) = &frame.usual();
        let took = if stands { self.over_input(view, frame, event) } else { self.coming_input(view, frame, event) };
        if took {
            view.request_frame();
        }
        took
    }

    /// One on its way leaves the chat as it was: only Esc and the presses on
    /// its card are for it.
    fn coming_input(&mut self, view: View, frame: &Frame, event: &Event) -> bool {
        match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) && k.code == ESCAPE && !k.composing => {
                self.glance = None;
                true
            }
            Event::Mouse(m) => {
                let area = self.glance_places(frame).0;
                let Some(g) = &mut self.glance else { return false };
                let Some(theme) = g.theme.filter(|_| g.of.file.coming_at(area, frame.scale, m.x, m.y)) else { return false };
                let outcome = g.of.file.glance_input(view, event, area, frame.scale, &theme);
                self.glance_does(view, outcome);
                true
            }
            _ => false,
        }
    }

    fn over_input(&mut self, view: View, frame: &Frame, event: &Event) -> bool {
        let (area, foot) = self.glance_places(frame);
        let Some(g) = &mut self.glance else { return false };
        let Some(theme) = g.theme else { return true };
        let types = g.of.file.takes_words();
        match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                if k.code == ESCAPE && !k.composing {
                    // Held, it closes one thing alone.
                    if !k.repeat && !g.of.file.glance_puts_away() {
                        self.glance = None;
                    }
                    return true;
                }
                if !types {
                    if pastes(k) {
                        return self.words_go_on(view);
                    }
                    let zooms = g.of.file.lineless() && looking::zoom_of(k).is_some();
                    if text_keys::types(k) && !zooms {
                        // It would choose in a question nobody sees under it.
                        if self.would_answer(k) {
                            self.glance = None;
                            return true;
                        }
                        return self.words_go_on(view);
                    }
                    let held = k.modifiers & (modifiers::COMMAND | modifiers::CONTROL) != 0;
                    if matches!(k.code, RETURN | ENTER | TAB | BACK | DELETE) && !(held && matches!(k.code, RETURN | ENTER)) {
                        return true;
                    }
                }
            }
            Event::Key(_) => return true,
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } if types => {}
            Event::Text(text) if text == " " => return true,
            Event::Marked { text, .. } if text.is_empty() => return true,
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Drop { .. } => return self.words_go_on(view),
            Event::Command(n) => {
                if let Some(how) = Zoom::asked(*n) {
                    return g.of.file.zoom_picture(view, how);
                }
                match Command::numbered(*n) {
                    Some(Command::CloseTerminal) => {
                        self.glance = None;
                        return true;
                    }
                    Some(command) => match takes(command) {
                        Some(true) => {}
                        Some(false) => return true,
                        None => return false,
                    },
                    None => return false,
                }
            }
            Event::Mouse(m) => match m.kind {
                MouseKind::Down if m.second() => {
                    self.glance_menu();
                    return true;
                }
                MouseKind::Down => {
                    if std::mem::replace(&mut g.fresh, false) && m.clicks > 1 {
                        g.fresh = true;
                        return true;
                    }
                    if foot.is_some_and(|foot| foot.contains(m.x, m.y)) {
                        self.glance = None;
                        return true;
                    }
                }
                // Of the press that opened it.
                MouseKind::Up | MouseKind::Dragged if g.fresh => return true,
                _ => {}
            },
            Event::Scroll(_) | Event::Pinch(_) | Event::Copy => {}
            _ => return false,
        }
        let outcome = g.of.file.glance_input(view, event, area, frame.scale, &theme);
        self.glance_does(view, outcome);
        true
    }

    /// Words typed over it go on in the field, the first letter with them,
    /// and so do files that are dropped.
    fn words_go_on(&mut self, view: View) -> bool {
        self.glance = None;
        view.request_frame();
        false
    }

    /// Does what the file answered.
    fn glance_does(&mut self, view: View, outcome: Outcome) {
        match outcome {
            Outcome::Close => self.glance = None,
            Outcome::InFiles => self.glance_in_files(),
            Outcome::Ask(_) => self.glance_quoted(),
            Outcome::Picture(bytes) => self.wants.push(Want::CopyPicture(bytes)),
            Outcome::Reveal(whole) => self.wants.push(Want::Show(whole)),
            Outcome::Link(url) => self.wants.push(Want::Open(self.terminal, url)),
            Outcome::File(path, line) => {
                if let Some(g) = &mut self.glance {
                    (g.onward, g.of.line) = (true, line);
                    g.of.file.select_own(view, path, line);
                }
            }
            _ => {}
        }
    }

    /// The same file in Files, at the line it is at here, and the chat is
    /// seen again.
    fn glance_in_files(&mut self) {
        let Some(g) = self.glance.take() else { return };
        let file = &g.of.file;
        let line = file.line_now().filter(|line| *line > 1).unwrap_or(g.of.line);
        // One a link led to is of the folder this was read in.
        let onward = || if g.of.way.is_empty() { file.path().map(str::to_owned) } else { file.places().map(|(_, whole)| whole) };
        let path = if g.onward { onward() } else { None }.unwrap_or(g.of.path);
        self.wants.push(Want::File(self.terminal, path, line));
    }

    /// The lines chosen in it, or the one it is at, as a quote of the chat.
    pub(super) fn glance_quote(&self) -> Option<Quote> {
        let g = self.glance.as_ref().filter(|g| g.stands())?;
        let (path, text, code) = g.of.file.chat_quote()?;
        let from = if g.of.way.is_empty() { path } else { format!("{}/{path}", g.of.way) };
        Some(Quote { from, text, code: Some(code), ..Quote::default() })
    }

    /// They go into the field, which is seen again.
    fn glance_quoted(&mut self) {
        if let Some(quote) = self.glance_quote() {
            self.glance = None;
            self.fill(&Fill::quote(quote));
        }
    }

    /// A right click on it: what can be done with what is chosen, and with
    /// the file.
    fn glance_menu(&mut self) {
        let Some(g) = &self.glance else { return };
        let mut lines = Vec::new();
        if !g.of.file.lineless() {
            lines.push((String::new(), false, "@copy".to_owned()));
            if self.glance_quote().is_some() {
                lines.push(("Add to Chat".to_owned(), false, "over:quote".to_owned()));
            }
            lines.push((String::new(), false, String::new()));
        }
        lines.push(("Open in Files".to_owned(), false, "over:files".to_owned()));
        lines.push(("Copy Path".to_owned(), false, "over:path".to_owned()));
        self.wants.push(Want::Pick(self.terminal, lines, None));
    }

    pub(super) fn glance_picked(&mut self, key: &str) {
        match key {
            "over:quote" => self.glance_quoted(),
            "over:files" => self.glance_in_files(),
            "over:path" => self.wants.extend(self.glance.as_ref().and_then(|g| g.of.file.places()).map(|(_, whole)| Want::Clipboard(whole))),
            _ => {}
        }
    }

    /// The pointer went elsewhere. Whether anything was lit.
    pub(super) fn glance_left(&mut self) -> bool {
        self.glance.as_mut().is_some_and(|g| g.of.file.unlight())
    }

    /// Does what a button of its head does.
    pub(super) fn glance_way(&mut self, way: Way) {
        match way {
            Way::Close => self.glance = None,
            Way::Files => self.glance_in_files(),
        }
    }

    /// What it is called, what stands in sight of it, and where: read out
    /// in the chat's place.
    pub(super) fn glance_heard(&self, frame: &Frame) -> Option<(String, String, Rect)> {
        let g = self.glance.as_ref().filter(|g| g.stands())?;
        let words = g.of.file.reads_out(READ_OUT);
        Some((g.of.file.path()?.to_owned(), words, self.glance_places(frame).0))
    }

    /// The file and its parts, for the control channel.
    pub(super) fn describe_glance(&self, frame: &Frame, out: &mut String) {
        let Some(g) = &self.glance else { return };
        let Some(theme) = g.theme else { return };
        let (frame, _size) = &frame.usual();
        for line in g.of.file.describe(self.glance_places(frame).0, frame.scale, &theme).lines() {
            let _ = writeln!(out, "over-{line}");
        }
        if let Some(r) = g.asks {
            let _ = writeln!(out, "over-asks {} {} {} {}", r.x, r.y, r.width, r.height);
        }
    }
}

/// Whether a key pastes: Control and V, which no menu has on Linux.
fn pastes(key: &Key) -> bool {
    cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0 && key.base.eq_ignore_ascii_case("v")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is about the conversation does nothing unseen under a file, and
    /// what is about the window is still the window's.
    #[test]
    fn a_command_is_for_the_file_for_nothing_or_for_the_window() {
        assert_eq!([Command::Find, Command::GoToLine, Command::ScrollToBottom].map(takes), [Some(true); 3]);
        assert_eq!([Command::NextMessage, Command::NextAccess, Command::ChooseModel].map(takes), [Some(false); 3]);
        assert_eq!([Command::NextPane, Command::AddToChat, Command::Help].map(takes), [None; 3]);
    }
}
