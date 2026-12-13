//! What the cards shown over the window share: how one is drawn.

use super::renderer::Mark;
use super::sidebar::Rect;
use super::theme::{Rgba, Theme};

/// Its corners, and its shadow's softness, in points.
pub const RADIUS: f64 = 14.0;
const SHADOW: f64 = 24.0;

/// A rectangle filled with `color`, its corners `radius` points round.
pub fn filled<'a>(rect: Rect, radius: f64, scale: f64, color: Rgba) -> Mark<'a> {
    let radius = (radius * scale).round().max(0.0) as u16;
    Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius, color }
}

/// The card: its shadow, a hairline ring, and its face.
pub fn frame(card: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let px = |points: f64| (points * scale).round() as i32;
    let soft = px(SHADOW) as u16;
    marks.push(Mark::Shadow {
        x: card.x,
        y: card.y + px(4.0),
        width: card.width as u16,
        height: card.height as u16,
        radius: px(RADIUS) as u16,
        soft,
        color: [0, 0, 0, 0x40],
    });
    let ring = px(0.5).max(1);
    marks.push(filled(
        Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring },
        RADIUS + 0.5,
        scale,
        theme.chrome.rule,
    ));
    let [r, g, b] = theme.chrome.card;
    marks.push(filled(card, RADIUS, scale, [r, g, b, 255]));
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
    pub fn icon(&mut self, rect: Rect, icon: super::icons::Icon, color: [u8; 3]) {
        let x = rect.x + (rect.width - self.px(14.)) / 2;
        let y = rect.y + (rect.height - self.px(14.)) / 2;
        self.marks.push(Mark::Icon { icon, x, y, color: tint(color, 255) });
    }
}
