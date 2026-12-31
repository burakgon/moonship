//! What floats over the window and belongs to no one screen: the one menu
//! every menu is drawn as, the tooltip, the toasts, and the sheet of the
//! look the seam's `look-sheet` word shows over everything.
use super::{Command, Event, MenuItem, MouseKind, Rect, View, Viewer, closing::UNDO_FOR, menu::Offer, reply};
use crate::app::windows;
use crate::app::{
    card::Paint,
    icons::Icon,
    look::{self, Toast},
    look_sheet,
    popup::{self, Anchor, Line, Popup, Row, Took, What},
    renderer::Mark,
    sidebar::page_profile::Sign,
    theme::Theme,
};
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// How long a toast stays, while the pointer is not on it; and one that
/// says why something could not be done, or what a person does next, which is
/// read, not glanced at.
const TOAST_FOR: Duration = Duration::from_secs(5);
const FAILED_FOR: Duration = Duration::from_secs(10);
/// How long until one is looked at again that stands until it is put away.
const MEANWHILE: Duration = Duration::from_secs(600);
/// The most toasts at once: an older one goes for a new one.
const TOASTS: usize = 3;

/// What floats, as the window holds it.
#[derive(Default)]
pub(super) struct Floating {
    /// The sheet of the look, in its theme, while it shows.
    sheet: Option<Theme>,
    /// The menu open.
    pub(super) menu: Option<Popup>,
    /// Where the pointer was last, in pixels, and whether what the window
    /// does now came of its press rather than of a key.
    pointer: (f64, f64),
    pressed: bool,
    /// The tip drawn last, to know when a wake brings another.
    tip: RefCell<Option<String>>,
    /// The toasts, the newest last; and the action the pointer is on.
    toasts: Vec<Shown>,
    over_action: Option<usize>,
    /// How many said what goes on: the number of the last.
    meanwhile: u32,
}

/// A toast as it shows: what it says, the command its action gives, and
/// since when it shows, or whether the pointer holds it.
pub(super) struct Shown {
    icon: Option<Icon>,
    /// It says that something could not be done: its mark in red.
    failed: bool,
    words: String,
    action: Option<(&'static str, isize)>,
    since: Instant,
    held: bool,
    /// It offers back what was closed last, which ends as it goes: no newer
    /// one takes its place.
    undo: bool,
    /// It says what goes on, and stands until that is over: its number.
    meanwhile: Option<u32>,
    /// It says what a person does next.
    next: bool,
}

impl Shown {
    /// How long it still stays, with the pointer not on it.
    fn left(&self) -> Duration {
        let stays = match self {
            Shown { meanwhile: Some(_), .. } => return MEANWHILE,
            Shown { next: true, .. } => FAILED_FOR,
            Shown { undo: true, .. } => UNDO_FOR,
            Shown { failed: true, .. } => FAILED_FOR,
            _ => TOAST_FOR,
        };
        stays.saturating_sub(self.since.elapsed())
    }
}

/// How an item of a menu looks beyond its words.
#[derive(Default)]
pub(super) struct Look {
    pub(super) icon: Option<Icon>,
    /// The tile of the project it stands for: its letters and its hue.
    pub(super) tile: Option<(String, usize)>,
    /// The mark of the browser's profile it stands for.
    pub(super) sign: Option<Sign>,
    pub(super) key: Option<String>,
    /// The command of the menu bar whose key that is.
    pub(super) command: Option<isize>,
    pub(super) danger: bool,
    pub(super) off: bool,
    pub(super) line: String,
    /// Its sub-menu: as drawn, and its items.
    pub(super) sub: Option<(Vec<Line>, Vec<MenuItem>)>,
    /// A second thing it does, by its words and number (0.31).
    pub(super) aside: Option<(String, isize)>,
    /// What it says under its name is a command it runs.
    pub(super) code: bool,
}

/// The lines a menu's items are drawn as.
pub(super) fn lines(items: &[MenuItem], looks: &[(usize, Look)]) -> Vec<Line> {
    let mut lines = Vec::new();
    for (at, item) in items.iter().enumerate() {
        let look = looks.iter().find(|(of, _)| *of == at).map(|(_, look)| look);
        let (title, key, tick, what): (String, String, bool, Option<What>) = match item {
            MenuItem::Action(title, selector, key, held) => {
                let what = match selector.to_bytes() {
                    b"copy:" => What::Copy,
                    b"paste:" => What::Paste,
                    _ => continue,
                };
                ((*title).to_owned(), popup::key_text(key, *held), false, Some(what))
            }
            MenuItem::Command(title, number, key, held) => ((*title).to_owned(), popup::key_text(key, *held), false, Some(What::Command(*number))),
            MenuItem::Choice(title, number) => (title.clone(), String::new(), false, Some(What::Command(*number))),
            MenuItem::Chosen(title, number) => (title.clone(), String::new(), true, Some(What::Command(*number))),
            MenuItem::Heading(title) if look.is_some_and(|look| look.sub.is_some()) => (title.clone(), String::new(), false, None),
            MenuItem::Heading(title) => {
                lines.push(Line::Caption(title.clone()));
                continue;
            }
            MenuItem::Separator => {
                if !matches!(lines.last(), None | Some(Line::Rule)) {
                    lines.push(Line::Rule);
                }
                continue;
            }
            MenuItem::Hidden(..) | MenuItem::Services => continue,
        };
        // A choice that says what it runs under its title, as the menus of
        // a project's actions and Open In give it.
        let (title, detail) = match title.split_once(desktop::window::MENU_DETAIL) {
            Some((title, detail)) => (title.to_owned(), detail.to_owned()),
            None => (title, String::new()),
        };
        // A menu is words only: an icon only where the row stands for
        // something that has one of its own, as a tab hidden from the strip.
        lines.push(Line::Row(Row {
            icon: look.and_then(|look| look.icon),
            tile: look.and_then(|look| look.tile.clone()),
            sign: look.and_then(|look| look.sign),
            tint: None,
            key: look.and_then(|look| look.key.clone()).unwrap_or(key),
            command: look.and_then(|look| look.command),
            danger: look.is_some_and(|look| look.danger),
            off: look.is_some_and(|look| look.off),
            line: look.map(|look| look.line.clone()).filter(|line| !line.is_empty()).unwrap_or(detail),
            code: look.is_some_and(|look| look.code),
            sub: look.and_then(|look| look.sub.as_ref().map(|(lines, _)| lines.clone())).unwrap_or_default(),
            title,
            tick,
            what,
            aside: look.and_then(|look| look.aside.clone()).map(|(words, number)| (words, What::Command(number))),
        }));
    }
    while matches!(lines.last(), Some(Line::Rule)) {
        lines.pop();
    }
    lines
}

impl Viewer {
    /// Opens a menu of `lines` under a button, or where the pointer is.
    pub(super) fn show_menu(&mut self, view: View, lines: Vec<Line>, under: Option<Rect>) {
        if lines.is_empty() {
            return;
        }
        let (x, y) = self.floating.pointer;
        let anchor = match under {
            Some(r) => Anchor::Under(r),
            None => Anchor::At(x.round() as i32, y.round() as i32),
        };
        self.floating.menu = Some(Popup::new(lines, anchor));
        view.tool_tip(None);
        view.request_frame();
    }

    /// The menu shown is a setting's: it stands under the end of `under`,
    /// the select at the end of its row, and reaches back over the row; and
    /// each choice's sentence goes on to a second line rather than being cut.
    pub(super) fn menu_of_a_setting(&mut self, under: Rect) {
        self.menu_in_lines();
        self.menu_to_end(under);
    }

    /// The menu open has sentences under its rows that say what each does:
    /// one goes on to a second line rather than being cut.
    pub(super) fn menu_in_lines(&mut self) {
        if let Some(menu) = &mut self.floating.menu {
            menu.two_lines = true;
        }
    }

    /// The menu open, under a button that ends its row or a "…" at the
    /// end of a head: its right edge under the button's, reaching back
    /// to its left. With no button it stays where the pointer is.
    pub(super) fn menu_to_end(&mut self, under: Rect) {
        if let Some(menu) = self.floating.menu.as_mut().filter(|_| under.width > 0) {
            menu.anchor = Anchor::UnderEnd(under);
        }
    }

    /// The menu open, over what stands at the foot of a list: its bottom
    /// over the top of `under`, where there is room above it.
    pub(super) fn menu_over(&mut self, under: Rect) {
        if let Some(menu) = self.floating.menu.as_mut() {
            menu.anchor = Anchor::Over(under);
        }
    }

    /// The button that was pressed last, where the pointer still is on it:
    /// a menu that comes of what it does stands under it. None where a key
    /// did the same, or the button draws a face of its own.
    pub(super) fn button_pressed(&self) -> Option<Rect> {
        let (x, y) = self.floating.pointer;
        crate::app::look::under_pointer().filter(|r| self.floating.pressed && r.contains(x, y))
    }

    /// The page that had the button pressed went with it: a menu that comes
    /// of what it did opens where the pointer is.
    pub(super) fn button_went(&mut self) {
        self.floating.pressed = false;
    }

    /// The button the open menu, or the agent picker, stands under or over:
    /// it shows lit while that is open.
    pub(super) fn menu_opener(&self) -> Option<Rect> {
        match &self.floating.menu {
            Some(menu) => menu.opener(),
            None => self.agent_picker.as_ref().map(|picker| picker.under()),
        }
    }

    /// Whether the menu that is open offers what `one` looks for.
    pub(super) fn menu_is_of(&self, one: impl Fn(&Offer) -> bool) -> bool {
        self.floating.menu.is_some() && self.offers.has(one)
    }

    pub(super) fn close_menu(&mut self, view: View) {
        if self.floating.menu.take().is_some() {
            view.request_frame();
        }
    }

    /// Says something for a moment at the bottom right, with an action
    /// such as Undo that gives a command of the menu bar, or of a menu.
    pub(super) fn toast(&mut self, view: View, icon: Option<Icon>, words: impl Into<String>, action: Option<(&'static str, isize)>) {
        let toasts = &mut self.floating.toasts;
        if toasts.len() >= TOASTS
            && let Some(oldest) = toasts.iter().position(|shown| !shown.undo)
        {
            toasts.remove(oldest);
        }
        toasts.push(Shown { icon, failed: false, words: words.into(), action, since: Instant::now(), held: false, undo: false, meanwhile: None, next: false });

        view.waker().wake_after(TOAST_FOR);
        view.request_frame();
    }

    /// Says what goes on until it is over: `meanwhile_over` with the number
    /// told back puts it away, for what came of it to be said.
    pub(super) fn toast_meanwhile(&mut self, view: View, icon: Option<Icon>, words: String) -> u32 {
        self.toast(view, icon, words, None);
        self.floating.meanwhile = self.floating.meanwhile.wrapping_add(1);
        if let Some(shown) = self.floating.toasts.last_mut() {
            shown.meanwhile = Some(self.floating.meanwhile);
        }
        self.floating.meanwhile
    }

    pub(super) fn meanwhile_over(&mut self, number: u32) {
        self.floating.toasts.retain(|shown| shown.meanwhile != Some(number));
        self.floating.over_action = None;
    }

    /// Takes away what offers a command that no longer does what it said.
    pub(super) fn withdraw(&mut self, command: isize) {
        self.floating.toasts.retain(|shown| shown.undo || shown.action.is_none_or(|(_, offered)| offered != command));
        self.floating.over_action = None;
    }

    /// Says what was closed, with the way back to it: the key that opens a
    /// closed page again presses it.
    pub(super) fn offer_undo(&mut self, view: View, icon: Icon, words: String) {
        self.withdraw(Command::ReopenTab as isize);
        self.toast(view, Some(icon), words, Some(("Undo", Command::ReopenTab as isize)));
        if let Some(shown) = self.floating.toasts.last_mut() {
            shown.undo = true;
            view.waker().wake_after(shown.left());
        }
    }

    /// Whether what was closed last is still offered back. Its time passes
    /// under an open menu too.
    pub(super) fn undo_stands(&mut self) -> bool {
        self.floating.toasts.iter().any(|shown| shown.undo && (shown.held || !shown.left().is_zero()))
    }

    pub(super) fn withdraw_undo(&mut self) {
        self.take_undo();
    }

    /// Takes the line that offers back what was closed last: that goes to
    /// another window.
    pub(super) fn take_undo(&mut self) -> Option<Shown> {
        self.floating.over_action = None;
        self.floating.toasts.extract_if(.., |shown| shown.undo).last()
    }

    /// Shows it here, for the time it has left.
    pub(super) fn put_undo(&mut self, view: View, mut shown: Shown) {
        // The pointer held it where it was.
        if std::mem::take(&mut shown.held) {
            shown.since = Instant::now();
        }
        view.waker().wake_after(shown.left());
        self.floating.toasts.push(shown);
        view.request_frame();
    }

    /// Says for a moment that something could not be done, and why.
    /// The same said again stands once, from now.
    pub(super) fn toast_failed(&mut self, view: View, words: impl Into<String>) {
        let words = words.into();
        self.floating.toasts.retain(|shown| !shown.failed || shown.words != words);
        self.toast(view, Some(Icon::Problem), words, None);
        if let Some(shown) = self.floating.toasts.last_mut() {
            shown.failed = true;
        }
    }

    /// The same in the window of its own that asked for what went wrong, or
    /// here where that closed since.
    pub(super) fn failed_where_asked(&mut self, view: View, asked: Option<View>, words: String) {
        let there = asked.is_some_and(|there| {
            let words = words.clone();
            windows::tell(there, windows::Word::Do(Box::new(move |there, view| there.toast_failed(view, words)))).is_ok()
        });
        if !there {
            self.toast_failed(view, words);
        }
    }

    /// What was said last has a button that gives a command.
    pub(super) fn toast_leads(&mut self, words: &'static str, command: isize) {
        if let Some(shown) = self.floating.toasts.last_mut() {
            shown.action = Some((words, command));
        }
    }

    /// What was said last tells what a person does next.
    pub(super) fn toast_says_next(&mut self) {
        if let Some(shown) = self.floating.toasts.last_mut() {
            shown.next = true;
        }
    }

    /// Where each toast stands: the newest at the bottom right, over the
    /// bar at the window's bottom, whose words it would hide, and over the
    /// field of a chat that reaches there, whose Send it would lie on, or
    /// the bar of an agent asleep or an action that failed, whose buttons
    /// it would, or those of a device beside; the older over it.
    fn toast_rects(&self) -> Vec<Rect> {
        let scale = self.glyphs.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        let mut y = self.over_read_sign(self.over_said_sign(self.bar.as_ref().map_or(h, |bar| bar.above()) - px(16.)));
        y = self.over_device_buttons(y);
        let chats = self.chats_in_sight();
        let mut rects: Vec<Rect> = self
            .floating
            .toasts
            .iter()
            .rev()
            .map(|shown| {
                let toast = Self::toast_of(shown, &self.theme);
                let wide = look::toast_wide(&toast, scale).min(w - px(32.)).min(px(420.)).max(0);
                let high = look::toast_high(&toast, wide, scale);
                y -= high;
                let r = Rect { x: w - px(16.) - wide, y, width: wide, height: high };
                if chats {
                    y = self.talks.over_feet(r, px(8.)).min(self.over_bars(r, px(8.))).max(px(16.));
                }
                let r = Rect { y, ..r };
                y -= px(8.);
                r
            })
            .collect();
        rects.reverse();
        rects
    }

    fn toast_of<'a>(shown: &'a Shown, theme: &Theme) -> Toast<'a> {
        let ink = if shown.failed { theme.status_label("error") } else { [0x8e, 0x8e, 0x93] };
        Toast { icon: shown.icon.map(|icon| (icon, ink)), words: &shown.words, action: shown.action.map(|(words, _)| words) }
    }

    /// Where a toast's action is, inside it.
    fn action_rect(&self, shown: &Shown, r: Rect) -> Option<Rect> {
        let scale = self.glyphs.scale;
        let words = shown.action?.0;
        let w = (crate::app::glyphs::Style::Heading.wide(words) * scale).ceil() as i32;
        let pad = (12. * scale).round() as i32;
        Some(Rect { x: r.x + r.width - pad - w - pad / 2, width: w + pad, ..r })
    }

    /// Copies words, and says so a moment; or says why it could not.
    pub(super) fn copy_and_say(&mut self, view: View, text: &str) {
        self.say_copied(view, view.set_pasteboard_text(text));
    }

    /// Says of what was put into the clipboard that it is there, or why not.
    pub(super) fn say_copied(&mut self, view: View, made: Result<(), String>) {
        match made {
            Ok(()) => self.toast(view, Some(Icon::Copy), "Copied", None),
            Err(reason) => self.toast(view, None, format!("Cannot copy: {reason}"), None),
        }
    }

    /// Whether a menu is open, which has every press, or a toast lies at a
    /// point.
    pub(super) fn floats_over(&self, x: f64, y: f64) -> bool {
        self.floating.menu.is_some() || !self.control && self.toast_rects().iter().any(|r| r.contains(x, y))
    }

    /// The toasts take a press on them, and go when their time is up.
    fn toasts_input(&mut self, view: View, event: &Event) -> bool {
        if self.floating.toasts.is_empty() {
            return false;
        }
        let rects = self.toast_rects();
        match event {
            Event::Wake => {
                let before = self.floating.toasts.len();
                self.floating.toasts.retain(|shown| shown.held || !shown.left().is_zero());
                if let Some(next) = self.floating.toasts.iter().filter(|shown| !shown.held).map(Shown::left).min() {
                    view.waker().wake_after(next);
                }
                if self.floating.toasts.len() != before {
                    view.request_frame();
                }
                false
            }
            Event::Mouse(mouse) => {
                let on = rects.iter().position(|r| r.contains(mouse.x, mouse.y));
                // Held while the pointer is on it; its whole time again once
                // it leaves.
                let mut changed = false;
                for (at, shown) in self.floating.toasts.iter_mut().enumerate() {
                    let held = on == Some(at);
                    if shown.held && !held {
                        shown.since = Instant::now();
                        view.waker().wake_after(shown.left());
                    }
                    changed |= shown.held != held;
                    shown.held = held;
                }
                let action = on.filter(|&at| self.floating.toasts.get(at).and_then(|shown| self.action_rect(shown, rects[at])).is_some_and(|r| r.contains(mouse.x, mouse.y)));
                changed |= std::mem::replace(&mut self.floating.over_action, action) != action;
                if changed {
                    view.request_frame();
                }
                let Some(at) = on else { return false };
                // The window's tests press where they mean to, a toast or not.
                if self.control && action.is_none() {
                    return false;
                }
                if mouse.kind == MouseKind::Down && mouse.button == 0 {
                    let shown = self.floating.toasts.remove(at);
                    self.floating.over_action = None;
                    view.request_frame();
                    if let (Some(_), Some((_, command))) = (action, shown.action) {
                        self.handle(view, Event::Command(command));
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// What floats takes an event first: the menu open takes all the
    /// pointer and the keys do, but what the system says.
    pub(super) fn floating_input(&mut self, view: View, event: &Event) -> bool {
        if let Event::Mouse(mouse) = event {
            self.floating.pointer = (mouse.x, mouse.y);
            self.floating.pressed |= matches!(mouse.kind, MouseKind::Down | MouseKind::Up);
            // A press puts the tip away, as the system's does.
            if mouse.kind == MouseKind::Down && view.put_tip_away() {
                view.request_frame();
            }
        }
        if matches!(event, Event::Key(_) | Event::Command(_)) {
            self.floating.pressed = false;
        }
        if matches!(event, Event::Wake) && view.held_tip() != *self.floating.tip.borrow() {
            view.request_frame();
        }
        if self.floating.menu.is_none() && self.toasts_input(view, event) {
            return true;
        }
        let Some(menu) = &mut self.floating.menu else { return false };
        let (size, scale) = (self.size, self.glyphs.scale);
        match event {
            Event::Wake => {
                if menu.tick(size, scale) {
                    view.request_frame();
                }
                return false;
            }
            Event::Focus(false) | Event::Close | Event::Resized { .. } => {
                self.close_menu(view);
                return false;
            }
            // A command of the menu bar closes it and is done; its own
            // items' numbers are the menu's to take. The key a row shows is
            // that row's while the menu is open: it acts on what the menu
            // is of, not on what is in front. Close Tab, where no row has
            // it, closes the menu alone.
            Event::Command(number) => {
                let own = menu.keyed(*number).map(|row| row.what.clone().filter(|_| !row.off));
                self.floating.menu = None;
                view.request_frame();
                let Some(what) = own else { return Command::numbered(*number) == Some(Command::CloseTerminal) };
                if let Some(What::Command(number)) = what {
                    self.handle(view, Event::Command(number));
                }
                return true;
            }
            // The window's tests type with a menu open as they did when the
            // system's menu showed nowhere: it closes and the keys go on.
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } if self.control => {
                self.close_menu(view);
                return false;
            }
            // And their right presses show what is there, wherever the
            // menu before stood.
            Event::Mouse(mouse) if self.control && mouse.kind == MouseKind::Down && mouse.button != 0 => {
                self.close_menu(view);
                return false;
            }
            Event::Frame | Event::Appearance | Event::Visible(_) | Event::Browser { .. } | Event::Picture(_) | Event::Focus(true) | Event::Copy => return false,
            _ => {}
        }
        let took = menu.input(event, size, scale);
        if let Some(rest) = menu.waits() {
            view.waker().wake_after(rest);
        }
        view.request_frame();
        match took {
            Took::Stay => true,
            Took::Pass => false,
            Took::Close => {
                self.floating.menu = None;
                // A press outside closes it; a right press opens what is
                // there at once, as the tests' presses always go on.
                matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Down && mouse.button == 0 && !self.control)
                    || !matches!(event, Event::Mouse(_))
            }
            Took::Choose(what) => {
                self.floating.menu = None;
                match what {
                    What::Command(number) => {
                        if !self.menu_input(view, &Event::Command(number)) {
                            self.handle(view, Event::Command(number));
                        }
                    }
                    What::Copy => self.handle(view, Event::Copy),
                    What::Paste => view.read_paste(),
                }
                true
            }
        }
    }

    /// `look-sheet THEME` shows the sheet in dark, slate, light or oled;
    /// `look-sheet off` takes it away.
    pub(super) fn obey_look(&mut self, view: View, words: &[&str]) {
        match words {
            ["off"] => {
                self.floating.sheet = None;
                view.request_frame();
                reply(Ok(()));
            }
            [word] => match look_sheet::theme(word) {
                Some(theme) => {
                    self.floating.sheet = Some(theme);
                    view.request_frame();
                    reply(Ok(()));
                }
                None => reply(Err(format!("no such look: {word}"))),
            },
            _ => reply(Err("look-sheet dark|slate|light|oled|off".into())),
        }
    }

    /// Draws what floats over all else.
    pub(super) fn draw_floating(&self, view: View, over: &mut Vec<Mark<'_>>) {
        let scale = self.glyphs.scale;
        self.draw_said_sign_over(over);
        self.draw_read_sign_over(over);
        if !self.floating.toasts.is_empty() {
            over.push(Mark::Clip(None));
            let mut p = Paint { marks: over, scale };
            for (at, (shown, r)) in self.floating.toasts.iter().zip(self.toast_rects()).enumerate() {
                look::toast(&mut p, r, &Self::toast_of(shown, &self.theme), self.floating.over_action == Some(at), &self.theme);
            }
        }
        if let Some(menu) = &self.floating.menu {
            over.push(Mark::Clip(None));
            menu.draw(self.size, scale, &self.theme, over);
        }
        // The tip of what the pointer rests on, under it; none over a menu.
        let tip = view.held_tip().filter(|_| self.floating.menu.is_none());
        if let Some(text) = &tip {
            over.push(Mark::Clip(None));
            let (name, key) = split_tip(text);
            let name = name.as_str();
            let (x, y) = self.floating.pointer;
            let anchor = Rect { x: x.round() as i32, y: y.round() as i32, width: 1, height: (16. * scale).round() as i32 };
            look::tooltip(&mut Paint { marks: over, scale }, self.size, anchor, name, key, &self.theme);
        }
        *self.floating.tip.borrow_mut() = tip;
        if let Some(theme) = &self.floating.sheet {
            over.push(Mark::Clip(None));
            look_sheet::draw(self.size, self.glyphs.scale, theme, over);
        }
    }

    pub(super) fn describe_floating(&self, rows: &mut String) {
        if let Some(menu) = &self.floating.menu {
            rows.push_str(&menu.describe(self.size, self.glyphs.scale));
        }
        for (at, (shown, r)) in self.floating.toasts.iter().zip(self.toast_rects()).enumerate() {
            let action = shown.action.map(|(words, _)| format!(" | {words}")).unwrap_or_default();
            rows.push_str(&format!("toast {at} {r} {}{action}\n", shown.words));
        }
        if let Some(theme) = &self.floating.sheet {
            rows.push_str(&format!("look-sheet {} 0 0 {} {}\n", theme.name, self.size.0, self.size.1));
        }
    }
}

/// A tip's words and its key, where it says one in brackets, as "Show the
/// sidebar (⌘B)": the key goes in a cap at its end.
fn split_tip(text: &str) -> (String, &str) {
    let keyish = |key: &str| key == "Esc" || key.contains(['⌘', '⌥', '⌃', '⇧']) || ["Ctrl+", "Alt+", "Shift+"].iter().any(|held| key.starts_with(held)) || key.starts_with('F') && (2..=3).contains(&key.len());
    if !text.contains('\n') {
        let mut from = 0;
        while let Some(open) = text[from..].find(" (").map(|at| from + at) {
            let Some(close) = text[open..].find(')').map(|at| open + at) else { break };
            let key = &text[open + 2..close];
            if keyish(key) {
                return (format!("{}{}", &text[..open], &text[close + 1..]), key);
            }
            from = close;
        }
    }
    (text.to_owned(), "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_person_does_next_stands_as_long_as_why_something_failed() {
        let since = Instant::now().checked_sub(UNDO_FOR + Duration::from_secs(1)).unwrap();
        let shown = |failed: bool, undo: bool, next: bool| Shown { icon: None, failed, words: String::new(), action: None, since, held: false, undo, meanwhile: None, next };
        assert!(shown(false, false, false).left().is_zero() && shown(false, true, false).left().is_zero());
        assert!([shown(true, false, false), shown(false, false, true), shown(false, true, true)].iter().all(|shown| !shown.left().is_zero()));
    }

    #[test]
    fn a_tips_key_in_brackets_goes_in_a_cap() {
        assert_eq!(split_tip("Show the sidebar (⌘B)"), ("Show the sidebar".into(), "⌘B"));
        assert_eq!(split_tip("What changed in this workspace (Ctrl+Alt+Shift+G)"), ("What changed in this workspace".into(), "Ctrl+Alt+Shift+G"));
        assert_eq!(split_tip("Split to the right (⌘D) · Right-click to split down"), ("Split to the right · Right-click to split down".into(), "⌘D"));
        assert_eq!(split_tip("Claude Code (beta)"), ("Claude Code (beta)".into(), ""));
        // A page's close says the key that closes it too.
        assert_eq!(split_tip("Close (Esc)"), ("Close".into(), "Esc"));
        assert_eq!(split_tip("Two (lines)\nhere (⌘B)"), ("Two (lines)\nhere (⌘B)".into(), ""));
    }
}
