//! What floats over the window and belongs to no one screen: the one menu
//! every menu is drawn as, the tooltip, the toasts, and the sheet of the
//! look the seam's `look-sheet` word shows over everything.
use super::{Event, MenuItem, MouseKind, Rect, View, Viewer, reply};
use crate::app::{
    icons::Icon,
    look_sheet,
    popup::{self, Anchor, Line, Popup, Row, Took, What},
    renderer::Mark,
    theme::Theme,
};

/// What floats, as the window holds it.
#[derive(Default)]
pub(super) struct Floating {
    /// The sheet of the look, in its theme, while it shows.
    sheet: Option<Theme>,
    /// The menu open.
    menu: Option<Popup>,
    /// Where the pointer was last, in pixels.
    pointer: (f64, f64),
}

/// How an item of a menu looks beyond its words.
#[derive(Default)]
pub(super) struct Look {
    pub(super) icon: Option<Icon>,
    pub(super) key: Option<String>,
    pub(super) danger: bool,
    pub(super) off: bool,
    pub(super) line: String,
    /// Its sub-menu: as drawn, and its items.
    pub(super) sub: Option<(Vec<Line>, Vec<MenuItem>)>,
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
        let icon = look.and_then(|look| look.icon).or_else(|| popup::icon_for(&title));
        lines.push(Line::Row(Row {
            icon,
            tint: None,
            key: look.and_then(|look| look.key.clone()).unwrap_or(key),
            danger: look.is_some_and(|look| look.danger) || popup::destroys(&title),
            off: look.is_some_and(|look| look.off),
            line: look.map(|look| look.line.clone()).unwrap_or_default(),
            sub: look.and_then(|look| look.sub.as_ref().map(|(lines, _)| lines.clone())).unwrap_or_default(),
            title,
            tick,
            what,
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

    /// Whether a menu is open.
    pub(super) fn menu_open(&self) -> bool {
        self.floating.menu.is_some()
    }

    pub(super) fn close_menu(&mut self, view: View) {
        if self.floating.menu.take().is_some() {
            view.request_frame();
        }
    }

    /// What floats takes an event first: the menu open takes all the
    /// pointer and the keys do, but what the system says.
    pub(super) fn floating_input(&mut self, view: View, event: &Event) -> bool {
        if let Event::Mouse(mouse) = event {
            self.floating.pointer = (mouse.x, mouse.y);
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
            // items' numbers are the menu's to take.
            Event::Command(_) => {
                self.floating.menu = None;
                view.request_frame();
                return false;
            }
            // The window's tests type with a menu open as they did when the
            // system's menu showed nowhere: it closes and the keys go on.
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } if self.control => {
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
                    What::Paste => {
                        if let Some(text) = view.pasteboard_text() {
                            self.handle(view, Event::Paste(text));
                        }
                    }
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
    pub(super) fn draw_floating(&self, over: &mut Vec<Mark<'_>>) {
        if let Some(menu) = &self.floating.menu {
            over.push(Mark::Clip(None));
            menu.draw(self.size, self.glyphs.scale, &self.theme, over);
        }
        if let Some(theme) = &self.floating.sheet {
            over.push(Mark::Clip(None));
            look_sheet::draw(self.size, self.glyphs.scale, theme, over);
        }
    }

    pub(super) fn describe_floating(&self, rows: &mut String) {
        if let Some(menu) = &self.floating.menu {
            rows.push_str(&menu.describe(self.size, self.glyphs.scale));
        }
        if let Some(theme) = &self.floating.sheet {
            rows.push_str(&format!("look-sheet {}\n", theme.name));
        }
    }
}
