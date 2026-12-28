//! Where a jump landed (0.48): a ring around the message or the step it led
//! to, which fades after a moment, for the eye to find it; and since 0.53 around
//! the field, where words were put into it from elsewhere.

use super::feed::{Body, Row};
use super::view::Talk;
use crate::app::card::{Paint, tint};
use crate::app::renderer::Mark;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use std::time::{Duration, Instant};

/// How long it stands as it came, and when it has gone.
const STANDS: Duration = Duration::from_millis(600);
const GONE: Duration = Duration::from_millis(1500);

/// How strong it is, of 255.
fn strength(since: Duration) -> u8 {
    let left = GONE.saturating_sub(since).as_secs_f64() / (GONE - STANDS).as_secs_f64();
    (left.min(1.) * 255.).round() as u8
}

/// What the ring is around, where that is the field: no item is called so.
const FIELD: &str = "field";

impl Talk {
    /// Something was put into the field from another part of the window.
    pub(super) fn land_in_field(&mut self) {
        self.land(FIELD.to_owned());
    }

    /// The ring around the field, whose card is `card`.
    pub(super) fn ring_field(&self, card: Rect, p: &mut Paint<'_, '_>, t: &Theme) {
        let Some((_, at)) = self.landed.as_ref().filter(|(id, _)| id == FIELD && card.height > 0) else { return };
        p.marks.push(Mark::Edge { x: card.x, y: card.y, width: card.width as u16, height: card.height as u16, radius: p.px(18.) as u16, line: p.px(2.) as u16, color: tint(t.accent(), strength(at.elapsed())) });
    }

    /// A jump led to item `id`.
    pub(super) fn land(&mut self, id: String) {
        (self.landed, self.landed_at) = (Some((id, Instant::now())), None);
        self.waker.wake_after(GONE + Duration::from_millis(5));
    }

    /// Whether the ring has gone since it was looked at last.
    pub(super) fn ring_goes(&mut self) -> bool {
        self.landed.take_if(|(_, at)| at.elapsed() >= GONE).is_some()
    }

    /// The ring, where `row` is what the jump led to: inside the edge of a
    /// message, around what has none.
    pub(super) fn ring(&self, row: &Row, (x, y): (i32, i32), p: &mut Paint<'_, '_>, t: &Theme) {
        let Some((_, at)) = self.landed.as_ref().filter(|(id, _)| *id == row.id) else { return };
        let (beside, over, radius) = if matches!(row.body, Body::Bubble { .. }) { (0., 0., 16.) } else { (8., 4., 10.) };
        let whole = Rect { x, y, width: p.px(row.width), height: p.px(row.height) };
        let r = self.landed_in(row, p, (x, y)).unwrap_or(whole);
        let r = Rect { x: r.x - p.px(beside), y: r.y - p.px(over), width: r.width + p.px(2. * beside), height: r.height + p.px(2. * over) };
        p.marks.push(Mark::Edge { x: r.x, y: r.y, width: r.width as u16, height: r.height as u16, radius: p.px(radius) as u16, line: p.px(2.) as u16, color: tint(t.accent(), strength(at.elapsed())) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_stands_for_a_moment_and_fades() {
        let at = |ms: u64| strength(Duration::from_millis(ms));
        assert_eq!([at(0), at(600), at(1050), at(1500), at(9000)], [255, 255, 128, 0, 0]);
    }
}
