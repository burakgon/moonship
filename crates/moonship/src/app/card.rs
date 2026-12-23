//! What the cards shown over the window share: how one is drawn.

use super::renderer::Mark;
use super::sidebar::Rect;
use super::theme::{Rgba, Theme};

/// A rectangle filled with `color`, its corners `radius` points round.
pub fn filled<'a>(rect: Rect, radius: f64, scale: f64, color: Rgba) -> Mark<'a> {
    let radius = (radius * scale).round().max(0.0) as u16;
    Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius, color }
}

/// The card: as anything that floats, its shadow, its face and a
/// one-pixel edge.
pub fn frame(card: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let mut p = Paint { marks, scale };
    super::look::float(&mut p, card, super::look::Float::Card, theme);
}

/// A smaller one, as for a word about what goes on, `radius` round.
pub fn small(card: Rect, radius: f64, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let mut p = Paint { marks, scale };
    super::look::surface(&mut p, card, radius, theme.plane(2), true, theme);
}

/// Round the control that keys go to: the ring, the control's face and
/// the ink's edge, what it says drawn over them.
pub fn ring(p: &mut Paint<'_, '_>, r: Rect, radius: f64, theme: &Theme) {
    super::look::ring(p, r, radius, theme);
    p.fill(r, radius, tint(theme.chrome.card, 0xff));
    super::look::edge(p, r, radius, tint(theme.accent(), 0xff));
}

/// What a field says a moment once what was typed in it is kept, and how
/// long: a tick and Saved, in the ink of what is done.
pub const SAVED: &str = "Saved";
pub const SAVED_FOR: std::time::Duration = std::time::Duration::from_secs(2);

/// How wide Saved and its tick are, in pixels.
pub fn saved_wide(scale: f64) -> i32 {
    (super::glyphs::Style::Note.wide(SAVED) * scale).ceil() as i32 + (16. * scale).round() as i32
}

/// Shared geometry for controls in the agent composer and connection list.
pub struct Paint<'m, 'a> {
    pub marks: &'m mut Vec<Mark<'a>>,
    pub scale: f64,
}
pub fn tint([r, g, b]: [u8; 3], alpha: u8) -> Rgba {
    [r, g, b, alpha]
}

impl Paint<'_, '_> {
    pub fn px(&self, n: f64) -> i32 {
        (n * self.scale).round() as i32
    }
    pub fn inset(&self, rect: Rect, h: f64, v: f64) -> Rect {
        let (x, y) = (self.px(h), self.px(v));
        Rect { x: rect.x + x, y: rect.y + y, width: (rect.width - 2 * x).max(0), height: (rect.height - 2 * y).max(0) }
    }
    /// The clip that what is painted now is under.
    pub fn clip(&self) -> Option<Rect> {
        self.marks.iter().rev().find_map(|mark| if let Mark::Clip(clip) = mark { Some(*clip) } else { None }).flatten()
    }
    pub fn fill(&mut self, rect: Rect, radius: f64, color: Rgba) {
        self.marks.push(filled(rect, radius, self.scale, color));
    }
    pub fn text(&mut self, rect: Rect, text: &str, style: super::glyphs::Style, align: super::renderer::Align, color: [u8; 3]) {
        if rect.width <= 0 || rect.height <= 0 {
            return;
        }
        let y = rect.y + rect.height / 2 + self.px(style.font().0 * 0.34);
        self.marks.push(Mark::Label { x: rect.x, y, width: rect.width as u16, text: text.to_owned().into(), style, size: super::glyphs::Size::now(), align, color });
    }
    /// Saved with its tick, from the start of `r`, as wide as
    /// `saved_wide`.
    pub fn saved(&mut self, r: Rect, theme: &Theme) {
        use super::{glyphs::Style, icons::Icon, renderer::Align};
        let ink = theme.status_label("done");
        self.sized(Rect { x: r.x, width: self.px(11.), ..r }, Icon::Check, 10., ink);
        self.text(Rect { x: r.x + self.px(14.), width: r.width - self.px(14.), ..r }, SAVED, Style::Note, Align::Start, ink);
    }

    /// An icon in the middle of `rect`, as large as most are drawn.
    pub fn icon(&mut self, rect: Rect, icon: super::icons::Icon, color: [u8; 3]) {
        self.sized(rect, icon, 16., color);
    }

    /// An icon in the middle of `rect`, in a box of `points`.
    pub fn sized(&mut self, rect: Rect, icon: super::icons::Icon, points: f64, color: [u8; 3]) {
        let side = self.px(points);
        let (x, y) = (rect.x + (rect.width - side) / 2, rect.y + (rect.height - side) / 2);
        self.marks.push(Mark::Icon { icon, side: side.max(1) as u16, x, y, color: tint(color, 255) });
    }
}
