//! What floats over the window and belongs to no one screen: the sheet of
//! the look, which the seam's `look-sheet` word shows over everything.
use super::{View, Viewer, reply};
use crate::app::{look_sheet, renderer::Mark, theme::Theme};

/// What floats, as the window holds it.
#[derive(Default)]
pub(super) struct Floating {
    /// The sheet of the look, in its theme, while it shows.
    sheet: Option<Theme>,
}

impl Viewer {
    /// `look-sheet THEME` shows the sheet in dark, light, oled or neutral;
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
            _ => reply(Err("look-sheet dark|light|oled|neutral|off".into())),
        }
    }

    /// Draws what floats over all else.
    pub(super) fn draw_floating(&self, over: &mut Vec<Mark<'_>>) {
        if let Some(theme) = &self.floating.sheet {
            over.push(Mark::Clip(None));
            look_sheet::draw(self.size, self.glyphs.scale, theme, over);
        }
    }

    pub(super) fn describe_floating(&self, rows: &mut String) {
        if let Some(theme) = &self.floating.sheet {
            rows.push_str(&format!("look-sheet {}\n", theme.name));
        }
    }
}
