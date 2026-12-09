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
    marks.push(Mark::Shadow { x: card.x, y: card.y + px(4.0), width: card.width as u16, height: card.height as u16, radius: px(RADIUS) as u16, soft, color: [0, 0, 0, 0x40] });
    let ring = px(0.5).max(1);
    marks.push(filled(Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring }, RADIUS + 0.5, scale, theme.chrome.rule));
    let [r, g, b] = theme.chrome.card;
    marks.push(filled(card, RADIUS, scale, [r, g, b, 255]));
}
