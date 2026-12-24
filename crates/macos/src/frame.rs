//! Where a window opens beside another, in AppKit's coordinates, which go up
//! from the screen's bottom.
use crate::frameworks::{CGPoint, CGRect, CGSize};

/// How far right of the other one it stands, and how far down from it.
const STEP: f64 = 28.;

/// The frame of a window of `size` beside the one at `there`: a step
/// further where one of `taken` stands already, and inside `room`, what
/// the screen has for windows. One that fills the screen shows beside it at
/// the left and over it: the new one is made smaller for that.
pub(crate) fn beside(there: CGRect, size: CGSize, taken: &[CGRect], room: Option<CGRect>) -> CGRect {
    let top = |r: &CGRect| r.origin.y + r.size.height;
    let (mut left, mut high) = (there.origin.x + STEP, top(&there) - STEP);
    while taken.iter().any(|r| (r.origin.x - left).abs() < 1. && (top(r) - high).abs() < 1.) {
        (left, high) = (left + STEP, high - STEP);
    }
    let CGSize { mut width, mut height } = size;
    if let Some(room) = room {
        width = width.min(room.origin.x + room.size.width - left);
        height = height.min(high - room.origin.y);
        // In the screen's corner less than half of it would be left: it
        // moves in there instead.
        if width < size.width / 2. || height < size.height / 2. {
            (width, height) = (size.width.min(room.size.width), size.height.min(room.size.height));
            left = left.min(room.origin.x + room.size.width - width);
            high = high.max(room.origin.y + height);
        }
    }
    CGRect { origin: CGPoint { x: left, y: high - height }, size: CGSize { width, height } }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window by its left, its top, its width and its height.
    fn window(left: f64, top: f64, width: f64, height: f64) -> CGRect {
        CGRect { origin: CGPoint { x: left, y: top - height }, size: CGSize { width, height } }
    }

    const SCREEN: CGRect = CGRect { origin: CGPoint { x: 0., y: 70. }, size: CGSize { width: 1710., height: 1000. } };

    #[test]
    fn a_window_opens_a_step_beside_another_and_over_none() {
        let main = window(200., 1000., 1280., 800.);
        let size = CGSize { width: 900., height: 700. };
        let first = beside(main, size, &[main], Some(SCREEN));
        assert_eq!(first, window(228., 972., 900., 700.));
        // The next one stands beside that, and one of another size too.
        let second = beside(main, size, &[main, first], Some(SCREEN));
        assert_eq!(second, window(256., 944., 900., 700.));
        let third = beside(main, CGSize { width: 640., height: 480. }, &[main, second, first], Some(SCREEN));
        assert_eq!(third, window(284., 916., 640., 480.));
    }

    #[test]
    fn a_window_opens_on_the_screen_of_the_one_it_stands_beside() {
        // Over a window that fills the screen it leaves a step of that in
        // sight.
        let whole = window(0., 1070., 1710., 1000.);
        assert_eq!(beside(whole, whole.size, &[whole], Some(SCREEN)), window(28., 1042., 1682., 972.));
        // Beside one in the corner it keeps its size and moves in.
        let corner = window(1400., 400., 900., 700.);
        assert_eq!(beside(corner, corner.size, &[corner], Some(SCREEN)), window(810., 770., 900., 700.));
        // The other one's screen may be left of the first and under it.
        let left = CGRect { origin: CGPoint { x: -1920., y: -300. }, size: CGSize { width: 1920., height: 1050. } };
        let there = window(-1900., 700., 1280., 800.);
        assert_eq!(beside(there, there.size, &[there], Some(left)), window(-1872., 672., 1280., 800.));
        // On none it stands beside it all the same.
        assert_eq!(beside(there, there.size, &[], None), window(-1872., 672., 1280., 800.));
    }
}
