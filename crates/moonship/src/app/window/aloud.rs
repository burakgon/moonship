//! An answer read aloud, as the window has it (0.51): the command and the
//! entry of an answer's menu that begin it and end it, what the bar in its
//! chat asks, the sign of it while that chat is not in sight, which stands
//! where that of talking does, and all that ends it: talking, another answer
//! that is read, in any window, and its tab being closed.
use super::*;
use crate::app::aloud::{self as reading, Aloud, Answer, Of, sign::{Part, Sign}};
use crate::app::talk::aloud::Asks;

const READ: &str = "Read Aloud";
const STOP: &str = "Stop Reading";
const RESUME: &str = "Resume Reading";
/// The word of its entry in the menu of an answer.
pub(super) const ALOUD: &str = "read-aloud";
/// Where the speed chosen last is kept.
const SPEED: &str = "ReadAloudSpeed";
/// The most room the sign takes at the window's foot, in points.
const MOST: f64 = 260.;

/// What a window reads aloud, and its sign as it was drawn last: where it
/// is, what of it the pointer is over, and what it holds.
#[derive(Default)]
pub(super) struct Reader {
    pub aloud: Aloud,
    titled: Option<(bool, bool)>,
    drawn: std::cell::RefCell<Vec<(Part, Rect)>>,
    hover: Option<Part>,
    held: Option<Part>,
}

impl Viewer {
    /// Looks for a voice once; the menu has the command while there is one,
    /// by what it does now.
    fn aloud_sync(&mut self, view: View) {
        let Reader { aloud, titled, .. } = &mut self.reader;
        aloud.begin(&view.waker());
        let now = (aloud.offered(), aloud.of().is_some());
        if *titled != Some(now) {
            *titled = Some(now);
            let _ = view.hide_item(Command::ReadAloud as isize, !now.0);
            let _ = view.retitle(Command::ReadAloud as isize, if now.1 { STOP } else { READ });
        }
    }

    /// An event, before anything else but talking has it: whether it was for
    /// what is read.
    pub(super) fn aloud_input(&mut self, view: View, event: &Event) -> bool {
        self.aloud_sync(view);
        let taken = match event {
            Event::Wake => {
                if self.reader.aloud.wake(Instant::now()) {
                    view.request_frame();
                }
                false
            }
            Event::Command(n) if Command::numbered(*n) == Some(Command::ReadAloud) => {
                self.read_last(view);
                true
            }
            Event::Mouse(mouse) => self.aloud_mouse(view, mouse),
            Event::Left => self.aloud_over(view, None),
            _ => false,
        };
        self.aloud_after(view);
        taken
    }

    /// Reads on as the answer is folded now.
    pub(super) fn aloud_folds(&mut self) {
        if let Some(folds) = self.reader.aloud.of().and_then(|of| self.talks.folds(&of.route, of.chat, &of.item)) {
            self.reader.aloud.fold(&folds, Instant::now());
        }
    }

    /// Says why nothing is read any more, and ends what is of a chat that
    /// has gone.
    fn aloud_after(&mut self, view: View) {
        self.aloud_folds();
        if let Some(why) = self.reader.aloud.take_failed() {
            self.toast(view, None, format!("This could not be read aloud: {why}."), None);
            view.request_frame();
        }
        let gone = |of: &Of| self.bar_at(&of.route).is_none_or(|bar| bar.projects.ready && !bar.ids().contains(&of.chat));
        if self.reader.aloud.of().is_some_and(gone) {
            self.aloud_stops(view);
        }
        self.aloud_sync(view);
    }

    /// The command: the last answer of the chat in front is read, or what is
    /// read is no more.
    fn read_last(&mut self, view: View) {
        if self.reader.aloud.of().is_some() {
            return self.aloud_stops(view);
        }
        if !self.reader.aloud.offered() {
            return;
        }
        let front = self.bar.as_ref().filter(|_| !self.voice_covered()).and_then(|bar| {
            let id = bar.selection()?;
            (self.talks.shows(&self.connection, bar, id) == Some(true)).then_some(id)
        });
        match front.and_then(|id| Some((id, self.talks.to_read(&self.connection, id, None)?))) {
            Some((id, answer)) => self.read(view, id, answer),
            None => self.toast(view, None, "Go to a chat with an answer first, then have it read.", None),
        }
    }

    /// Reads `answer` of the chat of `terminal`: whoever talks is heard to the
    /// end first, and nothing else is read, in any window.
    fn read(&mut self, view: View, terminal: u32, answer: Answer) {
        let now = Instant::now();
        self.voice.hush(now);
        self.voice_after(view, now);
        windows::tell_others(view, || windows::Word::Hush);
        if !self.control && let Some(speed) = native::remembered_number(SPEED).filter(|speed| reading::SPEEDS.contains(speed)) {
            self.reader.aloud.set_speed(speed, now);
        }
        self.reader.aloud.read(Of { route: self.connection.clone(), chat: terminal, item: answer.item }, &answer.words, answer.folds, now);
        self.aloud_after(view);
        view.request_frame();
    }

    /// What the menu of the answer `item` offers of reading it.
    pub(super) fn reads_item(&self, terminal: u32, item: &str) -> Option<&'static str> {
        let aloud = &self.reader.aloud;
        match aloud.reads(&self.connection, terminal, item) {
            Some(true) => Some(RESUME),
            Some(false) => Some(STOP),
            None => self.talks.to_read(&self.connection, terminal, Some(item)).filter(|_| aloud.offered()).map(|_| READ),
        }
    }

    /// The entry of that menu, pressed.
    pub(super) fn read_item(&mut self, view: View, terminal: u32, item: &str) {
        match self.reader.aloud.reads(&self.connection, terminal, item) {
            Some(true) => self.aloud_asked(view, Asks::Pause),
            Some(false) => self.aloud_stops(view),
            None => {
                if let Some(answer) = self.talks.to_read(&self.connection, terminal, Some(item)) {
                    self.read(view, terminal, answer);
                }
            }
        }
    }

    /// Does what the bar in its chat, or a press on a word there, asks.
    pub(super) fn aloud_asked(&mut self, view: View, asks: Asks) {
        let now = Instant::now();
        // Whoever has it go on is not heard over it.
        if matches!(asks, Asks::From(_)) || asks == Asks::Pause && self.reader.aloud.paused() {
            self.voice.hush(now);
            self.voice_after(view, now);
            windows::tell_others(view, || windows::Word::Hush);
        }
        let aloud = &mut self.reader.aloud;
        match asks {
            Asks::Pause => aloud.toggle(now),
            Asks::Stop => aloud.stop(),
            Asks::From(at) => aloud.read_from(at, now),
            Asks::Speed(speed) => {
                aloud.set_speed(speed, now);
                if self.control {
                    self.told_defaults.push(format!("{SPEED} {speed}"));
                } else {
                    native::remember_number(SPEED, Some(speed));
                }
            }
        }
        self.aloud_sync(view);
        view.request_frame();
    }

    /// Nothing is read any more.
    pub(super) fn aloud_stops(&mut self, view: View) {
        if self.reader.aloud.of().is_some() {
            self.reader.aloud.stop();
            self.aloud_sync(view);
            view.request_frame();
        }
    }

    /// Each chat shows what is read of it in the frame that begins.
    pub(super) fn aloud_frame(&self) {
        self.talks.reads(self.reader.aloud.shown(Instant::now()));
    }

    /// What its sign says, while there is one: its chat is not in sight, and
    /// nobody is talking out of sight.
    fn read_sign(&self) -> Option<Sign> {
        let of = self.reader.aloud.of()?;
        let covered = self.screen.is_some() || self.middle_open();
        if !covered && self.talks.reads_in_sight() || self.said_sign_shows() {
            return None;
        }
        let named = self.bar_at(&of.route)?.terminal_title(of.chat).into_owned();
        Some(Sign { named, paused: self.reader.aloud.paused(), floats: self.sign_strip().is_none() })
    }

    /// Whether it is there, for the strip to keep its room.
    pub(super) fn read_sign_shows(&self) -> bool {
        self.read_sign().is_some()
    }

    fn put_sign(&self, sign: &Sign, room: Rect, over: &mut Vec<Mark<'_>>) {
        let places = sign.places(room, self.glyphs.scale);
        sign.draw(&mut crate::app::card::Paint { marks: over, scale: self.glyphs.scale }, &self.theme, &places, self.reader.hover);
        *self.reader.drawn.borrow_mut() = places;
    }

    /// Draws it in the strip, under every card.
    pub(super) fn draw_read_sign(&self, over: &mut Vec<Mark<'_>>) {
        self.reader.drawn.borrow_mut().clear();
        if let (Some(sign), Some(room)) = (self.read_sign().filter(|sign| !sign.floats), self.sign_strip()) {
            self.put_sign(&sign, room, over);
        }
    }

    /// Draws it at the window's foot, over what covers the strip.
    pub(super) fn draw_read_sign_over(&self, over: &mut Vec<Mark<'_>>) {
        if let Some(sign) = self.read_sign().filter(|sign| sign.floats) {
            over.push(Mark::Clip(None));
            self.put_sign(&sign, self.sign_foot(MOST), over);
        }
    }

    /// Its top at the window's foot, which what else is said there stands
    /// over.
    pub(super) fn over_read_sign(&self, foot: i32) -> i32 {
        let drawn = self.reader.drawn.borrow();
        let floats = !drawn.is_empty() && self.read_sign().is_some_and(|sign| sign.floats);
        drawn.first().filter(|_| floats).map_or(foot, |(_, r)| foot.min(r.y - (8. * self.glyphs.scale).round() as i32))
    }

    /// What of the sign is at a point, where nothing lies over it.
    fn sign_part(&self, x: f64, y: f64) -> Option<Part> {
        let (part, _) = *self.reader.drawn.borrow().iter().find(|(_, r)| r.contains(x, y))?;
        let free = if self.sign_strip().is_none() { self.confirmation.is_none() } else { !self.card_in_front() && self.desk.page.is_none() };
        (free && !self.floats_over(x, y)).then_some(part)
    }

    /// The pointer is over this of the sign now, or over none of it: whether
    /// it is.
    fn aloud_over(&mut self, view: View, part: Option<Part>) -> bool {
        if self.reader.hover != part {
            self.reader.hover = part;
            let named = self.reader.aloud.of().and_then(|of| Some(self.bar_at(&of.route)?.terminal_title(of.chat).into_owned()));
            let tip = part.map(|part| match part {
                Part::Pause => if self.reader.aloud.paused() { "Resume" } else { "Pause" }.to_owned(),
                Part::Stop => crate::app::shortcuts::hint("Stop reading", Command::ReadAloud),
                Part::There => format!("Go to {}", named.unwrap_or_default()),
            });
            view.tool_tip(tip.as_deref());
            view.request_frame();
        }
        part.is_some()
    }

    fn aloud_mouse(&mut self, view: View, mouse: &native::Mouse) -> bool {
        let part = self.sign_part(mouse.x, mouse.y);
        match mouse.kind {
            MouseKind::Moved => {
                let over = self.aloud_over(view, part);
                if over {
                    native::set_pointer(Pointer::Link);
                }
                over
            }
            MouseKind::Down if mouse.button == 0 => {
                self.reader.held = part;
                part.is_some()
            }
            MouseKind::Dragged => self.reader.held.is_some(),
            MouseKind::Up if mouse.button == 0 => {
                let Some(held) = self.reader.held.take() else { return false };
                if part == Some(held) {
                    match held {
                        Part::Pause => self.aloud_asked(view, Asks::Pause),
                        Part::Stop => self.aloud_stops(view),
                        Part::There => self.shows_what_is_read(view),
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// To the chat something is read of, whatever is in front.
    fn shows_what_is_read(&mut self, view: View) {
        let Some(Of { route, chat, .. }) = self.reader.aloud.of().cloned() else { return };
        self.clear_front(view);
        self.visit_terminal(view, &route, chat);
        // It is the chat's, where the Terminal shows in its place.
        let hidden = self.bar.as_ref().is_some_and(|bar| bar.chat_of(chat).is_none() && self.talks.shows(&self.connection, bar, chat) == Some(false));
        if self.connection.same(&route) && hidden {
            self.show_form(view, chat, true);
        }
        view.request_frame();
    }

    /// What is read in words, for the seam.
    pub(super) fn describe_aloud(&self, rows: &mut String) {
        use std::fmt::Write as _;
        let Some((of, shown)) = self.reader.aloud.shown(Instant::now()) else { return };
        let _ = writeln!(rows, "aloud {} 0 0 0 0 {} | {} | {}", of.item, of.chat, shown.says, reading::named(shown.speed));
        let Some(sign) = self.read_sign() else { return };
        for (part, r) in self.reader.drawn.borrow().iter() {
            let said = if *part == Part::There { &sign.named } else { "" };
            let _ = writeln!(rows, "aloud-sign {} {} {} {} {} {} {said}", part.name(), r.x, r.y, r.width, r.height, if sign.floats { "foot" } else { "strip" });
        }
    }
}
