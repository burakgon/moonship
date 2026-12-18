//! What the cards shown over the window share: how one is drawn.

use super::renderer::Mark;
use super::sidebar::Rect;
use super::theme::{Rgba, Theme};

/// Its corners, in points.
pub const RADIUS: f64 = 16.0;

/// A rectangle filled with `color`, its corners `radius` points round.
pub fn filled<'a>(rect: Rect, radius: f64, scale: f64, color: Rgba) -> Mark<'a> {
    let radius = (radius * scale).round().max(0.0) as u16;
    Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius, color }
}

/// The card: its shadow, a hairline ring, and its face.
pub fn frame(card: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let px = |points: f64| (points * scale).round() as i32;
    // Far and soft, as of something held well above the window, and a close
    // one that parts its edge from what is right behind it.
    let dark = theme.is_dark();
    let far = if dark { [0, 0, 0, 0x90] } else { [0x1a, 0x26, 0x40, 0x2c] };
    let near = if dark { [0, 0, 0, 0x50] } else { [0x1a, 0x26, 0x40, 0x14] };
    for (down, soft, color) in [(16.0, 44.0, far), (2.0, 8.0, near)] {
        marks.push(Mark::Shadow {
            x: card.x,
            y: card.y + px(down),
            width: card.width as u16,
            height: card.height as u16,
            radius: px(RADIUS) as u16,
            soft: px(soft) as u16,
            color,
        });
    }
    let ring = px(0.5).max(1);
    marks.push(filled(
        Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring },
        RADIUS + 0.5,
        scale,
        theme.chrome.edge,
    ));
    let [r, g, b] = theme.chrome.card;
    marks.push(filled(card, RADIUS, scale, [r, g, b, 255]));
}

/// A smaller one, as for a word about what goes on: an edge and a close
/// shadow.
pub fn small(card: Rect, radius: f64, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let px = |points: f64| (points * scale).round() as i32;
    let alpha = if theme.is_dark() { 0x80 } else { 0x20 };
    marks.push(Mark::Shadow {
        x: card.x,
        y: card.y + px(4.0),
        width: card.width as u16,
        height: card.height as u16,
        radius: px(radius) as u16,
        soft: px(16.0) as u16,
        color: [0, 0, 0, alpha],
    });
    let ring = px(0.5).max(1);
    let edge = Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring };
    marks.push(filled(edge, radius + 0.5, scale, theme.chrome.edge));
    marks.push(filled(card, radius, scale, tint(theme.chrome.card, 255)));
}

/// Round the control that keys go to.
pub fn ring(p: &mut Paint<'_, '_>, r: Rect, radius: f64, theme: &Theme) {
    // Four thin edges would leave the corners open: a larger shape behind
    // does not, and the control is drawn over it.
    let edge = p.px(2.);
    let around = Rect { x: r.x - edge, y: r.y - edge, width: r.width + 2 * edge, height: r.height + 2 * edge };
    p.fill(around, radius + 2., tint(theme.accent(), 0xc0));
    p.fill(r, radius, tint(theme.chrome.card, 0xff));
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
    pub fn fill(&mut self, rect: Rect, radius: f64, color: Rgba) {
        self.marks.push(filled(rect, radius, self.scale, color));
    }
    pub fn text(&mut self, rect: Rect, text: &str, style: super::glyphs::Style, align: super::renderer::Align, color: [u8; 3]) {
        if rect.width <= 0 || rect.height <= 0 {
            return;
        }
        let y = rect.y + rect.height / 2 + self.px(style.font().0 * 0.34);
        self.marks.push(Mark::Label { x: rect.x, y, width: rect.width as u16, text: text.to_owned().into(), style, align, color });
    }
    pub fn find(&mut self, rect: Rect, label: &str, shortcut: &str, ink: [u8; 3]) {
        use super::{glyphs::Style, icons::Icon, renderer::Align};
        let leading = self.px(28.);
        // Drop the shortcut first when the user narrows the sidebar.
        let key = self.px(if cfg!(target_os = "linux") { 86. } else { 46. });
        let show = rect.width >= leading + self.px(85.) + key;
        let end = if show { key } else { self.px(6.) };
        self.icon(Rect { width: leading, ..rect }, Icon::Search, ink);
        self.text(
            Rect { x: rect.x + leading, width: rect.width - leading - end, ..rect },
            label,
            Style::Message,
            Align::Start,
            ink,
        );
        if show {
            self.text(
                Rect { x: rect.x + rect.width - key, width: key - self.px(8.), ..rect },
                shortcut,
                Style::Note,
                Align::End,
                ink,
            );
        }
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
