//! A deliberate update review and the installed What's New screen.
//! The overlay owns input but not the workspace behind it.
mod layout;

use super::*;
use crate::app::releases::Preview;
use crate::update::Version;
use layout::Layout;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Close,
    GitHub,
    Check,
    Retry,
    Install(Version),
    Restart(Version),
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Self::Close => "close",
            Self::GitHub => "github",
            Self::Check => "check",
            Self::Retry => "retry",
            Self::Install(_) => "install",
            Self::Restart(_) => "restart",
        }
    }
}

#[derive(PartialEq, Eq)]
struct Page {
    // None is the installed history, independent of a background check.
    stage: Option<Stage>,
    preview: Option<Preview>,
    blocked: bool,
    can_check: bool,
}

impl Page {
    fn target(&self) -> Option<Version> {
        self.stage.as_ref().and_then(Stage::target)
    }

    fn actions(&self) -> Vec<Action> {
        let mut actions = vec![Action::GitHub];
        if matches!(self.preview, Some(Preview::Unavailable(_))) {
            actions.push(Action::Retry);
        }
        actions.push(Action::Close);
        match self.stage {
            Some(Stage::Replaced(v)) if !self.blocked => actions.push(Action::Restart(v)),
            Some(Stage::Ready(v) | Stage::Available(v))
                if !self.blocked && !matches!(self.preview, Some(Preview::Loading)) =>
            {
                actions.push(Action::Install(v))
            }
            None | Some(Stage::Failed(_) | Stage::Newest) if self.can_check => {
                actions.push(Action::Check)
            }
            _ => {}
        }
        actions
    }
}

pub(super) struct Panel {
    page: Page,
    layout: Layout,
    offset: f64,
    selected: Action,
    keyboard: bool,
    hover: Option<Action>,
    pressed: Option<Action>,
    drag: Option<f64>,
}

impl Panel {
    fn new(page: Page, size: (usize, usize), scale: f64) -> Self {
        let layout = Layout::new(&page, size, scale);
        Self {
            page,
            layout,
            offset: 0.,
            selected: Action::Close,
            keyboard: false,
            hover: None,
            pressed: None,
            drag: None,
        }
    }

    fn reset_pointer(&mut self) {
        self.hover = None;
        self.pressed = None;
        self.drag = None;
    }

    pub(super) fn resize(&mut self, size: (usize, usize), scale: f64) {
        if self.layout.size == size && self.layout.scale == scale {
            return;
        }
        let position = self.offset / self.layout.limit().max(1.);
        self.layout = Layout::new(&self.page, size, scale);
        self.offset = position * self.layout.limit();
        self.reset_pointer();
    }

    fn step(&mut self, forward: bool) {
        let choices = self.page.actions();
        let i = choices
            .iter()
            .position(|a| *a == self.selected)
            .unwrap_or(0);
        let direction = if forward { 1 } else { choices.len() - 1 };
        self.selected = choices[(i + direction) % choices.len()];
        self.keyboard = true;
    }

    fn scroll(&mut self, points: f64) {
        self.offset = (self.offset + points * self.layout.scale).clamp(0., self.layout.limit());
    }

    fn key(&mut self, code: u16, held: usize, repeat: bool) -> Option<Action> {
        self.reset_pointer();
        let page = self.layout.page();
        match (code, held) {
            (ESCAPE, _) if !repeat => return Some(Action::Close),
            (RETURN | ENTER | 0x31, 0) if !repeat => return Some(self.selected),
            (TAB | RIGHT, 0) => self.step(true),
            (TAB, modifiers::SHIFT) | (LEFT, 0) => self.step(false),
            (0x73, _) | (UP, modifiers::COMMAND) => self.offset = 0.,
            (0x77, _) | (DOWN, modifiers::COMMAND) => self.offset = self.layout.limit(),
            (UP, 0) => self.scroll(-24.),
            (DOWN, 0) => self.scroll(24.),
            (0x74, _) => self.scroll(-page),
            (0x79, _) => self.scroll(page),
            _ => {}
        }
        None
    }

    fn mouse(&mut self, kind: MouseKind, x: f64, y: f64) -> Option<Action> {
        let at = self.layout.at(x, y);
        self.hover = at;
        let track = self.layout.track();
        let thumb = self.layout.thumb(self.offset);
        let scroll = self.layout.limit() > 0. && track.contains(x, y);
        native::set_pointer(if at.is_some() {
            Pointer::Link
        } else {
            Pointer::Arrow
        });
        match kind {
            MouseKind::Down => {
                self.keyboard = false;
                self.selected = Action::Close;
                self.pressed = at;
                if scroll {
                    if thumb.contains(x, y) {
                        self.drag = Some(y - f64::from(thumb.y));
                    } else {
                        let by = self.layout.page();
                        self.scroll(if y < f64::from(thumb.y) { -by } else { by });
                    }
                }
            }
            MouseKind::Dragged => {
                if let Some(delta) = self.drag {
                    let space = f64::from((track.height - thumb.height).max(1));
                    let ratio = (y - delta - f64::from(track.y)) / space;
                    self.offset = ratio.clamp(0., 1.) * self.layout.limit();
                }
            }
            MouseKind::Up => {
                self.drag = None;
                return self.pressed.take().filter(|a| at == Some(*a));
            }
            _ => {}
        }
        None
    }
}

impl Viewer {
    pub(super) fn open_version(&mut self, view: View) {
        if let Some(u) = &self.updater && let stage = u.stage() && stage != Stage::Quiet {
            if !matches!(stage, Stage::Replaced(_)) {
                u.inspect();
            }
            self.present_notes(view, Some(stage), false);
        } else {
            self.show_notes(view, false);
        }
        view.tool_tip(None);
        native::set_pointer(Pointer::Arrow);
    }

    pub(super) fn block_restart(&self) -> bool {
        self.unsaved_files()
            || self.unsent().is_some()
            || self.changes.as_ref().is_some_and(Changes::writing)
    }

    pub(super) fn show_notes(&mut self, view: View, check: bool) {
        self.switching = None;
        if !check && let Some(bar) = &mut self.bar {
            bar.read_notes();
        }
        let stage = if let Some(u) = &self.updater {
            if check {
                u.check_now();
            }
            u.inspect();
            let stage = u.stage();
            (check || matches!(stage, Stage::Replaced(_))).then_some(stage)
        } else {
            check.then_some(Stage::Manual)
        };
        self.present_notes(view, stage, false);
        view.tool_tip(None);
        native::set_pointer(Pointer::Arrow);
    }

    fn present_notes(&mut self, view: View, stage: Option<Stage>, retry: bool) {
        let target = stage.as_ref().and_then(Stage::target);
        let preview = target.and_then(|v| {
            self.updater
                .as_ref()
                .map(|u| u.preview(v, retry, view.waker()))
        });
        let page = Page {
            stage,
            preview,
            blocked: target.is_some() && self.block_restart(),
            can_check: self.updater.is_some(),
        };
        if self.notes.as_ref().is_some_and(|p| p.page == page) {
            return;
        }
        let mut panel = Panel::new(page, self.size, self.glyphs.scale);
        if let Some(old) = &self.notes
            && old.page.target() == panel.page.target()
            && old.page.preview == panel.page.preview
        {
            panel.offset = old.offset.min(panel.layout.limit());
        }
        self.notes = Some(panel);
        view.request_frame();
    }

    pub(super) fn sync_notes(&mut self, view: View, stage: &Stage) {
        // Keep the outcome of a manual check until the reader closes the
        // overlay, even after its six-second sidebar message times out.
        if matches!(stage, Stage::Quiet)
            || !self.notes.as_ref().is_some_and(|p| p.page.stage.is_some() || matches!(stage, Stage::Replaced(_)))
        {
            return;
        }
        self.present_notes(view, Some(stage.clone()), false);
    }

    fn note_action(&mut self, view: View, action: Action) {
        let Some(panel) = &self.notes else { return };
        match action {
            Action::GitHub => match panel.page.target() {
                Some(v) => self.open(&format!(
                    "https://github.com/burakgon/moonship/releases/tag/v{v}"
                )),
                None => self.open("https://github.com/burakgon/moonship/releases"),
            },
            Action::Retry => self.present_notes(view, panel.page.stage.clone(), true),
            Action::Check => self.show_notes(view, true),
            Action::Install(version) | Action::Restart(version) => {
                if let Some(u) = &self.updater {
                    if !self.block_restart() {
                        if matches!(action, Action::Restart(_)) {
                            u.restart(version);
                        } else {
                            u.confirm(version);
                        }
                    }
                    self.sync_notes(view, &u.stage());
                }
            }
            Action::Close => {
                self.notes = None;
                native::set_pointer(Pointer::Arrow);
            }
        }
        view.request_frame();
    }

    pub(super) fn notes_input(&mut self, view: View, event: &Event) -> bool {
        // The footer is part of the window, not a workspace destination.
        // Consume the complete click before documents or pages interpret
        // it as a request to return to the terminal behind them.
        if self.notes.is_none()
            && let Event::Mouse(m) = event
            && m.button == 0
            && matches!(m.kind, MouseKind::Down | MouseKind::Up | MouseKind::Dragged)
        {
            let over = self
                .bar
                .as_ref()
                .is_some_and(|b| b.button_at(m.x, m.y) == Some(Button::Update));
            if m.kind == MouseKind::Down && over && !self.blocking_dialog() {
                self.pressed = Some(Pressed::Button(Button::Update));
                return true;
            }
            if matches!(self.pressed, Some(Pressed::Button(Button::Update))) {
                if m.kind == MouseKind::Up {
                    self.pressed = None;
                    if over && !self.blocking_dialog() {
                        self.open_version(view);
                    }
                    return true;
                }
                if m.kind == MouseKind::Dragged {
                    return true;
                }
            }
        }
        let command = match event {
            Event::Command(n) => Command::numbered(*n),
            _ => None,
        };
        if self.bar.is_some()
            && matches!(command, Some(Command::WhatsNew | Command::CheckForUpdates))
        {
            self.show_notes(view, command == Some(Command::CheckForUpdates));
            return true;
        }
        if command == Some(Command::Quit) || matches!(event, Event::Close) {
            // Document prompts must be in front when Quit requests one.
            if self.notes.take().is_some() {
                view.request_frame();
            }
            return false;
        }
        let Some(panel) = &mut self.notes else {
            return false;
        };
        let action = match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) && !k.composing => {
                panel.key(k.code, k.modifiers, k.repeat)
            }
            Event::Mouse(m) if m.button == 0 || m.kind == MouseKind::Moved => {
                let old = panel.hover;
                let action = panel.mouse(m.kind, m.x, m.y);
                if m.kind == MouseKind::Moved && old == panel.hover {
                    return true;
                }
                action
            }
            Event::Scroll(s) => {
                panel.scroll(-s.dy * if s.precise { 1. } else { 42. });
                None
            }
            Event::Copy => {
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text("");
                }
                return true;
            }
            Event::Command(_) => match command {
                Some(Command::CloseTerminal) => Some(Action::Close),
                Some(Command::PageUp) => panel.key(0x74, 0, false),
                Some(Command::PageDown) => panel.key(0x79, 0, false),
                Some(Command::ScrollToTop) => panel.key(0x73, 0, false),
                Some(Command::ScrollToBottom) => panel.key(0x77, 0, false),
                _ => return true,
            },
            Event::Focus(false) | Event::Visible(false) | Event::Resized { .. } | Event::Left => {
                panel.reset_pointer();
                view.request_frame();
                return false;
            }
            Event::Key(_)
            | Event::Text(_)
            | Event::Marked { .. }
            | Event::Drop { .. }
            | Event::Paste(_)
            | Event::Mouse(_) => return true,
            _ => return false,
        };
        if let Some(a) = action {
            self.note_action(view, a);
        } else {
            view.request_frame();
        }
        true
    }
}
