//! A named file can take two round trips to arrive. Own input from the
//! moment the link is followed, including while waiting for the catalog.
use super::{Action, Files, Job, Outcome, editor::Editor, layout::Bounds};
use crate::app::{menus::Command, multiline, theme::Theme};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::time::{Duration, Instant};

pub(super) struct Opening {
    pub path: String,
    pub line: usize,
    pub draft: multiline::Editor,
    pub confirming: bool,
    reveal: Option<Instant>,
    pub rejected: bool,
    /// When it was asked for: where its arc is in its turn.
    pub since: Instant,
}

impl Opening {
    pub fn new(view: View, path: String, line: usize) -> Box<Self> {
        // Fast reads should go straight to the file, with no dialog flash.
        let delay = Duration::from_millis(150);
        let reveal = Some(Instant::now() + delay);
        view.waker().wake_after(delay);
        Box::new(Self {
            path,
            line,
            draft: multiline::Editor::new(String::new()),
            confirming: false,
            reveal,
            rejected: false,
            since: Instant::now(),
        })
    }

    pub fn wake(&mut self, view: View) {
        if self.reveal.is_some_and(|when| when <= Instant::now()) {
            self.reveal = None;
            view.request_frame();
        }
    }

    pub fn edited(&self) -> bool {
        !self.draft.field.value.is_empty() || !self.draft.field.composing.is_empty()
    }

    pub fn insert_into(&self, editor: &mut Editor) -> Result<(), &'static str> {
        if !self.edited() {
            return Ok(());
        }
        if !editor.doc.editable {
            return Err("It is read only. Copy what you typed.");
        }
        let field = &self.draft.field;
        let at = editor.field.cursor;
        // Use the ordinary editor's size, read-only and undo checks. Never
        // replay commands (particularly Save) against the new document.
        editor.replace(&field.value)?;
        editor.field.cursor = at + field.cursor;
        editor.field.anchor = at + field.anchor;
        editor.field.composing.clone_from(&field.composing);
        editor.field.composing_cursor = field.composing_cursor;
        Ok(())
    }
}

impl Files {
    pub(super) fn visible_opening(&self) -> Option<&Opening> {
        self.opening
            .as_deref()
            .filter(|o| o.reveal.is_none() || o.edited() || o.rejected || !self.busy())
    }

    pub(super) fn opening_input(
        &mut self,
        view: View,
        event: &Event,
        b: Bounds,
        theme: &Theme,
    ) -> Outcome {
        use Action::*;
        let target = if let Event::Mouse(m) = event
            && self.visible_opening().is_some()
        {
            self.scene(b, theme, false).hit(m.x, m.y)
        } else {
            None
        };
        let Some(o) = &mut self.opening else {
            return Outcome::Stay;
        };
        let mut action = None;
        let mut accepted = true;
        match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                let primary = k.modifiers & modifiers::COMMAND != 0
                    || (cfg!(target_os = "linux") && k.modifiers & modifiers::CONTROL != 0);
                if !k.composing && (k.code == 0x35 || primary && k.base.eq_ignore_ascii_case("w")) {
                    action = Some(Cancel);
                } else if !o.confirming {
                    accepted = match k.code {
                        0x24 | 0x4c if !k.composing && !primary => o.draft.insert("\n"),
                        0x30 if !k.composing && !primary => o.draft.insert("\t"),
                        _ => o.draft.key(view, k, b.body, b.scale),
                    };
                }
            }
            Event::Text(t) | Event::Paste(t) if !o.confirming => accepted = o.draft.insert(t),
            Event::Marked { text, selected } if !o.confirming => {
                o.draft.field.composing.clone_from(text);
                o.draft.field.composing_cursor = *selected;
            }
            Event::Copy => action = Some(Copy),
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::CloseTerminal) => action = Some(Cancel),
                Some(Command::SelectAll) => o.draft.select_all(),
                _ => {}
            },
            Event::Mouse(m) => {
                if !o.confirming && o.edited() && o.draft.mouse(m, b.body, b.scale) {
                    self.pressed = None;
                } else if m.kind == MouseKind::Down && m.button == 0 {
                    self.pressed = target;
                } else if m.kind == MouseKind::Up && m.button == 0 && self.pressed.take() == target
                {
                    action = target;
                } else if m.kind == MouseKind::Moved {
                    self.hover = target;
                    window::set_pointer(if target.is_some() {
                        Pointer::Link
                    } else if !o.confirming && o.edited() && b.body.contains(m.x, m.y) {
                        Pointer::Text
                    } else {
                        Pointer::Arrow
                    });
                }
            }
            Event::Scroll(s) if o.edited() && b.body.contains(s.x, s.y) => {
                o.draft.scroll(s.dy, s.precise, b.body, b.scale)
            }
            Event::Left => self.hover = None,
            _ => {}
        }
        o.rejected |= !accepted;
        view.request_frame();
        match action {
            Some(Copy) => {
                let f = &o.draft.field;
                let _ = view.set_pasteboard_text(f.selected_text().unwrap_or(&f.value));
            }
            Some(Cancel) if o.edited() => o.confirming = !o.confirming,
            Some(Discard | Cancel) => {
                self.pending = None;
                self.opening = None;
                self.issue = None;
                self.notice = None;
                self.pressed = None;
                self.hover = None;
                if self.editor.is_none() {
                    return Outcome::Close;
                }
            }
            Some(Refresh) => self.request(view, Job::Catalog),
            _ => {}
        }
        Outcome::Stay
    }
}
