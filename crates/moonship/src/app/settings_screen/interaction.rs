//! Pointer capture belongs to this local dialog, not to the active terminal.
//! A transport wake, terminal redraw or a tracking update is not a button up.
use super::{Control, SettingsScreen};
use desktop::window::{Mouse, MouseKind, modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Backdrop,
    Card,
    Button(Control),
}

pub(crate) enum Action {
    None,
    Redraw,
    Reflow,
    Dismiss,
    Use(Control),
}

impl SettingsScreen {
    fn hit(&self, x: f64, y: f64) -> Hit {
        match self.control_at(x, y) {
            Some(control) => Hit::Button(control),
            None if self.inside(x, y) => Hit::Card,
            None => Hit::Backdrop,
        }
    }

    pub fn unpoint(&mut self, cancel: bool) -> bool {
        let was = self.hover.take().is_some();
        if cancel {
            self.pressed = None;
        }
        was
    }

    pub fn mouse(&mut self, mouse: &Mouse) -> Action {
        let now = self.hit(mouse.x, mouse.y);
        let old = (self.hover, self.pressed);
        self.hover = Some(now);
        match mouse.kind {
            MouseKind::Down => {
                let primary = mouse.button == 0
                    && !(cfg!(target_os = "macos") && mouse.modifiers & modifiers::CONTROL != 0);
                self.pressed = primary.then_some(now);
            }
            MouseKind::Up
                if mouse.button == 0
                    && let Some(from) = self.pressed.take() =>
            {
                if from != now {
                    if let Hit::Button(control) = from {
                        self.click(Some(control));
                        return Action::Reflow;
                    }
                    return Action::Redraw;
                }
                return match now {
                    Hit::Backdrop | Hit::Button(Control::Done) => Action::Dismiss,
                    Hit::Card => {
                        self.click(None);
                        Action::Reflow
                    }
                    Hit::Button(control) => {
                        self.click(Some(control));
                        Action::Use(control)
                    }
                };
            }
            _ => {}
        }
        if old != (self.hover, self.pressed) {
            Action::Redraw
        } else {
            Action::None
        }
    }
}
