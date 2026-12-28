//! The room around a picture. A plan without a title is laid out under an
//! empty band where that would stand, and a chart on a sheet of a fixed size:
//! more than a little of it is only distance, in a conversation above all.
use super::shifted;
use crate::list::{Anchor, Color, Item, List, Step};
use crate::Widths;

/// So much room at a side is as it was meant; what has more keeps this.
const LOOSE: f64 = 20.0;
const KEPT: f64 = 10.0;

/// Takes the room off that nothing is in, at each side of `list`.
pub(super) fn cropped(list: &mut List, paper: Color, widths: &Widths) {
    let mut held = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for item in list.items.iter().filter(|item| !sheet(item, list.width, list.height, paper)) {
        let [left, top, right, foot] = bounds(item, widths);
        held = [held[0].min(left), held[1].min(top), held[2].max(right), held[3].max(foot)];
    }
    if held[0] > held[2] || held[1] > held[3] {
        return;
    }
    let less = [held[0], held[1], list.width - held[2], list.height - held[3]].map(|room| if room > LOOSE { room - KEPT } else { 0.0 });
    if less == [0.0; 4] {
        return;
    }
    // What it lay on is as large as the picture is then.
    let (width, height) = (list.width, list.height);
    list.items.retain(|item| !sheet(item, width, height, paper));
    shifted(&mut list.items, -less[0], -less[1]);
    list.width -= less[0] + less[2];
    list.height -= less[1] + less[3];
}

/// Whether `item` is only the ground all of it lies on, in the color of what
/// is around it.
fn sheet(item: &Item, width: f64, height: f64, paper: Color) -> bool {
    let Item::Shape { steps, paint, .. } = item else { return false };
    let [left, top, right, foot] = reach(steps);
    paint.stroke.is_none() && paint.fill == Some(paper) && right - left >= width - 2.0 && foot - top >= height - 2.0
}

fn reach(steps: &[Step]) -> [f64; 4] {
    let mut all = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut meet = |x: f64, y: f64| all = [all[0].min(x), all[1].min(y), all[2].max(x), all[3].max(y)];
    for step in steps {
        match *step {
            Step::Move(x, y) | Step::Line(x, y) => meet(x, y),
            Step::Curve(a, b, c, d, x, y) => [(a, b), (c, d), (x, y)].into_iter().for_each(|(x, y)| meet(x, y)),
            Step::Close => {}
        }
    }
    all
}

/// How far `item` reaches: left, up, right and down.
pub(super) fn bounds(item: &Item, widths: &Widths) -> [f64; 4] {
    match item {
        Item::Shape { steps, paint, .. } => {
            let line = paint.stroke.map_or(0.0, |stroke| stroke.width / 2.0);
            let [left, top, right, foot] = reach(steps);
            [left - line, top - line, right + line, foot + line]
        }
        Item::Word { text, x, y, anchor, size, bold, turn, .. } => {
            let wide = widths.of(text, *bold) * size;
            let from = match anchor {
                Anchor::Start => 0.0,
                Anchor::Middle => -wide / 2.0,
                Anchor::End => -wide,
            };
            let (sin, cos) = turn.to_radians().sin_cos();
            let corners = [(from, -size * 0.8), (from + wide, -size * 0.8), (from, size * 0.25), (from + wide, size * 0.25)];
            corners.into_iter().map(|(along, down)| (x + along * cos - down * sin, y + along * sin + down * cos)).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |all, (x, y)| [all[0].min(x), all[1].min(y), all[2].max(x), all[3].max(y)])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list::{boxed, Paint, Rect};

    fn shape(x: f64, y: f64, width: f64, height: f64, fill: Color) -> Item {
        Item::Shape { steps: boxed(Rect { x, y, width, height }, 0.0), paint: Paint { fill: Some(fill), stroke: None }, holes: Vec::new() }
    }

    #[test]
    fn only_room_that_nothing_is_in_goes_and_a_little_of_it_stays() {
        let list = |items: Vec<Item>| List { kind: "gantt".into(), width: 400.0, height: 300.0, base: None, items };
        let paper = 0xffff_ffff;
        let mut one = list(vec![shape(0.0, 0.0, 400.0, 300.0, paper), shape(12.0, 90.0, 300.0, 160.0, 0x2f62_f0ff)]);
        cropped(&mut one, paper, &Widths::default());
        // Twelve at the left are as they were meant, the others are ten.
        assert_eq!((one.width, one.height, one.items.len()), (322.0, 180.0, 1));
        assert_eq!(bounds(&one.items[0], &Widths::default()), [12.0, 10.0, 312.0, 170.0]);
        // One that fills its room stays, with the ground it lies on.
        let full = vec![shape(0.0, 0.0, 400.0, 300.0, paper), shape(8.0, 8.0, 384.0, 284.0, 0x2f62_f0ff)];
        let mut other = list(full.clone());
        cropped(&mut other, paper, &Widths::default());
        assert_eq!((other.width, other.height, other.items), (400.0, 300.0, full));
    }
}
