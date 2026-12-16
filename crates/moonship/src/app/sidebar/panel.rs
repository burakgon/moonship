//! The panel at the right tells what changed in the workspace in front, or
//! lists its files. What is in it belongs to the window; its place, its
//! width and the choice between the two are here.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Panel {
    #[default]
    Changes,
    Files,
}

impl Panel {
    const ALL: [Panel; 2] = [Panel::Changes, Panel::Files];

    pub(super) fn name(self) -> &'static str {
        match self {
            Panel::Changes => "changes",
            Panel::Files => "files",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Panel::Changes => "Changes",
            Panel::Files => "Files",
        }
    }

    pub(super) fn tip(self) -> &'static str {
        match self {
            Panel::Changes if cfg!(target_os = "linux") => "What changed in this workspace (Ctrl+Alt+Shift+G)",
            Panel::Changes => "What changed in this workspace (⌥⌘G)",
            Panel::Files => "The files of this workspace",
        }
    }
}

/// How wide it starts, and the least and the most a drag makes it.
pub const WIDTH: f64 = 304.0;
const LEAST: f64 = 240.0;
const MOST: f64 = 520.0;
/// What the card keeps beside it.
const CARD: f64 = 424.0;

impl Bar {
    /// The room there is for a panel, in pixels.
    fn panel_room(&self) -> i32 {
        let start = if self.beside() { self.side() } else { self.px(size::EDGE) };
        self.size.0 as i32 - start - self.px(CARD + 2. * size::EDGE)
    }

    /// Whether the window has room for the panel beside the card.
    pub fn panel_fits(&self) -> bool {
        self.panel_room() >= self.px(LEAST) && self.size.1 as i32 >= self.px(300.)
    }

    /// The panel's column, from the window's top to its bottom.
    pub fn panel(&self) -> Option<Rect> {
        if self.panel_hidden || !self.panel_fits() {
            return None;
        }
        let width = self.panel_room().min(self.px(self.panel_width));
        Some(Rect { x: self.size.0 as i32 - self.px(size::EDGE) - width, y: 0, width, height: self.size.1 as i32 })
    }

    /// What the panel has under the choice between its two sides.
    pub fn panel_area(&self) -> Option<Rect> {
        let panel = self.panel()?;
        let top = self.px(size::EDGE + size::STRIP);
        Some(Rect { y: top, height: panel.height - top - self.px(size::EDGE), ..panel })
    }

    pub fn panel_grip(&self, x: f64, y: f64) -> bool {
        self.panel().is_some_and(|panel| (x - f64::from(panel.x - self.px(size::EDGE / 2.))).abs() < 5. * self.scale && y >= 0. && y < f64::from(panel.height))
    }

    pub fn resize_panel(&mut self, width: f64) -> bool {
        let most = (f64::from(self.panel_room()) / self.scale).clamp(LEAST, MOST);
        let width = width.round().clamp(LEAST, most);
        std::mem::replace(&mut self.panel_width, width) != width
    }

    pub fn remembered_panel(width: f64) -> f64 {
        width.clamp(LEAST, MOST)
    }

    /// The choice between its two sides, on the line of the tabs.
    pub(super) fn sections(&self) -> Vec<(Button, Rect)> {
        let Some(panel) = self.panel() else { return Vec::new() };
        let height = self.px(size::TAB);
        let mut x = panel.x;
        Panel::ALL
            .into_iter()
            .map(|section| {
                let width = self.wide(Style::Tab, section.label()) + self.px(20.);
                let rect = Rect { x, y: self.px(size::LINE) - height / 2, width, height };
                x += width + self.px(2.);
                (Button::Section(section), rect)
            })
            .collect()
    }

    pub(super) fn panel_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let mut p = Paint { marks, scale: self.scale };
        for (button, r) in self.sections() {
            let Button::Section(section) = button else { continue };
            let chosen = section == self.panel;
            let over = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            if chosen || over {
                p.fill(r, 8., if chosen { c.focus } else { c.hover });
            }
            p.text(r, section.label(), Style::Tab, Align::Center, if chosen || over { c.label } else { c.secondary });
        }
    }

    pub(super) fn panel_texts() -> impl Iterator<Item = (Style, String)> {
        Panel::ALL.into_iter().map(|section| (Style::Tab, section.label().to_owned()))
    }
}
