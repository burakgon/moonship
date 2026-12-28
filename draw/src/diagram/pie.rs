//! A pie as large as what it says. merman draws each with a radius of 185
//! points, whatever it is of: with three numbers it took most of a window's
//! height. Its words keep their size; what they name stands beside it as
//! before.
use super::SIZE;
use crate::list::{Item, List, Step};
use crate::Widths;

const RADIUS: f64 = 116.0;
/// From the pie to the names of its parts, and around the whole.
const BESIDE: f64 = 24.0;
const AROUND: f64 = 10.0;
/// The room a title takes over it, and where in that its words stand.
const TITLE: f64 = 40.0;
const UNDER: f64 = 22.0;

/// Draws the pie of `list` again in its own size; one whose names do not
/// stand at its right is left as it is.
pub(super) fn smaller(list: &mut List, widths: &Widths) {
    let Some(((x, y), radius)) = circle(&list.items) else { return };
    let within = |(px, py): (f64, f64)| (px - x).hypot(py - y) <= radius + 2.0;
    // The parts and what stands on them, the names beside them, the title.
    let (mut parts, mut names, mut title) = (Vec::new(), Vec::new(), None);
    for item in std::mem::take(&mut list.items) {
        match &item {
            Item::Word { bold: true, y: at, .. } if *at < y - radius => title = Some(item),
            Item::Word { x, y, .. } if within((*x, *y)) => parts.push(item),
            Item::Shape { steps, .. } if points(steps).into_iter().all(within) => parts.push(item),
            _ => names.push(item),
        }
    }
    let wide = |text: &str, size: f64, bold: bool| widths.of(text, bold) * size;
    let mut around = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for item in &names {
        let (left, top, right, foot) = match item {
            Item::Word { text, x, y, size, bold, .. } => (*x, y - size * 0.75, x + wide(text, *size, *bold), y + size * 0.25),
            Item::Shape { steps, .. } => points(steps).into_iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |(a, b, c, d), (x, y)| (a.min(x), b.min(y), c.max(x), d.max(y))),
        };
        around = [around[0].min(left), around[1].min(top), around[2].max(right), around[3].max(foot)];
    }
    let over = if title.is_some() { TITLE } else { AROUND };
    let high = (2.0 * RADIUS).max(around[3] - around[1]);
    let middle = over + high / 2.0;
    let mut width = 2.0 * (AROUND + RADIUS);
    let by = RADIUS / radius;
    let place = |(px, py): (f64, f64)| (AROUND + RADIUS + (px - x) * by, middle + (py - y) * by);
    parts.iter_mut().for_each(|item| moved(item, &place));
    if !names.is_empty() {
        let (left, down) = (width - AROUND + BESIDE - around[0], middle - (around[1] + around[3]) / 2.0);
        names.iter_mut().for_each(|item| moved(item, &|(x, y)| (x + left, y + down)));
        width = around[2] + left + AROUND;
    }
    let mut items: Vec<Item> = parts.into_iter().chain(names).collect();
    if let Some(Item::Word { mut size, text, anchor: _, bold, italic, color, turn, .. }) = title {
        size = size.min(SIZE * 1.15);
        let wider = ((wide(&text, size, bold) + 2.0 * AROUND).min(800.0) - width).max(0.0);
        items.iter_mut().for_each(|item| moved(item, &|(x, y)| (x + wider / 2.0, y)));
        width += wider;
        items.push(Item::Word { text, x: width / 2.0, y: UNDER, anchor: crate::list::Anchor::Middle, size, bold, italic, color, turn, room: Some(width) });
    }
    (list.width, list.height, list.items) = (width, over + high + AROUND, items);
}

/// The middle of the pie and its radius: where all of its parts meet, or of
/// the one that is all of it.
fn circle(items: &[Item]) -> Option<((f64, f64), f64)> {
    let curved = |item: &&Item| matches!(item, Item::Shape { steps, .. } if steps.iter().any(|step| matches!(step, Step::Curve(..))));
    let parts: Vec<&Item> = items.iter().filter(curved).collect();
    let Item::Shape { steps, .. } = parts.first()? else { return None };
    let ends = points(steps);
    let middle = steps.iter().rev().find_map(|step| if let Step::Line(x, y) = *step { Some((x, y)) } else { None });
    let middle = middle.or_else(|| {
        let (least, most) = ends.iter().fold(((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)), |(a, b), p| ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1))));
        (parts.len() == 1).then_some(((least.0 + most.0) / 2.0, (least.1 + most.1) / 2.0))
    })?;
    let radius = ends.iter().map(|p| (p.0 - middle.0).hypot(p.1 - middle.1)).fold(0.0, f64::max);
    (radius > RADIUS).then_some((middle, radius))
}

/// Where its steps end.
fn points(steps: &[Step]) -> Vec<(f64, f64)> {
    steps
        .iter()
        .filter_map(|step| match *step {
            Step::Move(x, y) | Step::Line(x, y) | Step::Curve(_, _, _, _, x, y) => Some((x, y)),
            Step::Close => None,
        })
        .collect()
}

fn moved(item: &mut Item, to: &dyn Fn((f64, f64)) -> (f64, f64)) {
    match item {
        Item::Word { x, y, .. } => (*x, *y) = to((*x, *y)),
        Item::Shape { steps, .. } => {
            for step in steps {
                match step {
                    Step::Move(x, y) | Step::Line(x, y) => (*x, *y) = to((*x, *y)),
                    Step::Curve(a, b, c, d, x, y) => {
                        ((*a, *b), (*c, *d), (*x, *y)) = (to((*a, *b)), to((*c, *d)), to((*x, *y)));
                    }
                    Step::Close => {}
                }
            }
        }
    }
}
