//! The marks of the coding agents, each as its maker draws it and in one
//! color: they say at a glance which agent is meant. They belong to their
//! owners. Their outlines are paths as SVG writes them.

use super::{Form, Icon, Part, Point, curve};

/// Claude's burst.
const CLAUDE: &str = "\
     m50.2 170.3 50.4 -28.3 0.8 -2.5 -0.8 -1.4h-2.5l-8.4 -0.5 -28.8 -0.8 -25 -1 -24.2 -1.3 -6.1 -1.3L0 125.8l0.6 -3.8 5.1 \
     -3.4 7.3 0.6 16.2 1.1 24.3 1.7 17.6 1 26.1 2.7h4.1l0.6 -1.7 -1.4 -1 -1.1 -1 -25.1 -17 -27.2 -18 -14.3 -10.4 -7.7 -5.2 \
     -3.9 -4.9 -1.7 -10.8 7 -7.7 9.4 0.6 2.4 0.6 9.5 7.3 20.4 15.8L94.8 91.9l3.9 3.2 1.6 -1.1 0.2 -0.8 -1.8 -2.9 -14.5 \
     -26.1 -15.4 -26.6 -6.9 -11 -1.8 -6.6c-0.6 -2.7 -1.1 -5 -1.1 -7.8l8 -10.8L71.4 0 82 1.4l4.5 3.9 6.6 15.1 10.7 23.8 \
     16.6 32.3 4.9 9.6 2.6 8.9 1 2.7h1.7v-1.6l1.4 -18.2 2.5 -22.4 2.5 -28.8 0.8 -8.1 4 -9.7 8 -5.2 6.2 3 5.1 7.3 -0.7 4.7 \
     -3 19.8 -6 31 -3.9 20.7h2.3l2.6 -2.6 10.5 -13.9 17.6 -22 7.8 -8.7 9.1 -9.7 5.8 -4.6h11l8.1 12.1 -3.6 12.4 -11.3 14.4 \
     -9.4 12.2 -13.5 18.1 -8.4 14.5 0.8 1.2 2 -0.2 30.5 -6.5 16.5 -3 19.6 -3.4 8.9 4.1 1 4.2 -3.5 8.6 -21 5.2 -24.6 4.9 \
     -36.7 8.7 -0.5 0.3 0.5 0.6 16.5 1.6 7.1 0.4h17.3l32.2 2.4 8.4 5.6 5.1 6.8 -0.8 5.2 -13 6.6 -17.5 -4.1 -40.8 -9.7 -14 \
     -3.5h-1.9v1.2l11.7 11.4 21.4 19.3 26.8 24.9 1.4 6.2 -3.4 4.9 -3.6 -0.5 -23.5 -17.7 -9.1 -8 -20.5 -17.3h-1.4v1.8l4.7 \
     6.9 25 37.6 1.3 11.5 -1.8 3.8 -6.5 2.3 -7.1 -1.3 -14.6 -20.5 -15.1 -23.1 -12.2 -20.7 -1.5 0.8 -7.2 77.4 -3.4 4 -7.8 3 \
     -6.5 -4.9 -3.4 -8 3.4 -15.7 4.1 -20.5 3.4 -16.3 3 -20.3 1.8 -6.7 -0.1 -0.5 -1.5 0.2 -15.3 21 -23.3 31.4 -18.4 19.7 \
     -4.4 1.8 -7.6 -4 0.7 -7.1 4.3 -6.3 25.5 -32.4 15.4 -20.1 9.9 -11.6 -0.1 -1.7h-0.6L44.1 198.1l-12.1 1.6 -5.2 -4.9 0.6 \
     -8 2.5 -2.6 20.4 -14 -0.1 0.1Z";

/// OpenAI's knot, for Codex.
const OPENAI: &str = "\
     M252.8 108.8C289.2 99 326.3 110.3 351.1 135.1C385.1 126.1 422.9 134.9 449.5 161.5C476.1 188.1 484.9 225.9 475.9 259.9\
     V259.9C500.7 284.7 511.9 321.8 502.2 358.2C492.4 394.6 464.2 421.1 430.2 430.2C421.1 464.2 394.6 492.4 358.2 502.2\
     C321.8 512 284.7 500.7 259.9 475.9C225.9 484.9 188.2 476.1 161.5 449.5C134.9 422.9 126.1 385.1 135.1 351.1C110.3 \
     326.3 99 289.2 108.8 252.8C118.6 216.4 146.8 189.9 180.8 180.8C189.9 146.8 216.4 118.6 252.8 108.8ZM374.3 407.1C374.3 \
     411.3 372.1 415.1 368.5 417.1L283.7 466.1C302.5 480.6 327.6 486.5 352.2 479.9C387 470.5 410.1 439.3 410.6 405V317.7\
     C410.6 315.1 409.1 312.6 406.8 311.3L374.3 292.5V407.1ZM251.9 415.9C248.3 418 243.9 418 240.3 415.9L155.5 366.9C152.4 \
     390.4 159.8 415.1 177.9 433.1H177.9C203.3 458.6 241.9 463 271.9 446.2L347.4 402.6C349.7 401.3 351.1 398.8 351.1 396.2\
     V358.6L251.9 415.9ZM368.6 220.6C366.3 219.3 363.5 219.3 361.2 220.6L328.6 239.4L427.9 296.7C431.5 298.8 433.7 302.6 \
     433.7 306.8V404.7C455.6 395.7 473.2 376.9 479.9 352.2C489.2 317.4 473.7 281.9 444.2 264.3L368.6 220.6ZM177.3 206.3\
     C155.4 215.3 137.8 234.1 131.1 258.8C121.8 293.6 137.3 329.2 166.8 346.7L242.4 390.4C244.7 391.7 247.5 391.7 249.8 \
     390.4L282.4 371.6L183.1 314.3C179.5 312.2 177.3 308.4 177.3 304.3V206.3ZM259.8 279.1V331.9L305.5 358.2L351.1 331.9\
     V279.1L305.5 252.8L259.8 279.1ZM327.3 144.9C308.5 130.4 283.4 124.5 258.8 131.2C224 140.5 200.9 171.7 200.4 206V293.3\
     C200.4 295.9 201.9 298.4 204.2 299.7L236.7 318.5V203.9C236.7 199.7 238.9 195.9 242.5 193.9L327.3 144.9ZM433.1 177.9\
     C407.7 152.4 369.1 148 339.1 164.8L263.6 208.4C261.3 209.7 259.9 212.2 259.9 214.8V252.4L359.1 195.1C362.7 193 367.1 \
     193 370.7 195.1L455.5 244.1C458.6 220.6 451.2 195.9 433.1 177.9H433.1Z";

/// Pi's letter.
const PI: &str = "\
     M165.3 165.3H517.4V400H400V517.4H282.6V634.7H165.3ZM282.6 282.6V400H400V282.6ZM517.4 400H634.7V634.7H517.4Z";

/// OpenCode's frame, and what it holds.
const OPENCODE: &str = "\
     M384 416H128V96H384V416ZM320 160H192V352H320V160Z";
const OPENCODE_INSIDE: &str = "M320 224V352H192V224H320Z";

/// Antigravity's arch.
const ANTIGRAVITY: &str = "\
     M256 20C330 20 357 90 382 186C404 270 430 368 478 428C500 450 512 462 512 478C512 488 504 493 492 493C452 493 410 438 \
     380 386C340 318 322 275 256 275C190 275 172 318 132 386C102 438 60 493 20 493C8 493 0 488 0 478C0 462 12 450 34 428\
     C82 368 108 270 130 186C155 90 182 20 256 20Z";

/// A mark's parts, in the middle of its box, at a size that keeps it as
/// heavy as the icons beside it.
pub(super) fn parts(icon: Icon) -> Vec<Part> {
    let (path, side) = match icon {
        Icon::Claude => (CLAUDE, 13.2),
        Icon::Codex => (OPENAI, 13.2),
        Icon::Pi => (PI, 11.0),
        Icon::OpenCode => (OPENCODE, 12.4),
        Icon::Antigravity => (ANTIGRAVITY, 13.0),
        _ => return vec![],
    };
    let drawn = contours(path);
    let all = || drawn.iter().flatten();
    let least = all().fold((f64::MAX, f64::MAX), |least, at| (least.0.min(at.0), least.1.min(at.1)));
    let most = all().fold((f64::MIN, f64::MIN), |most, at| (most.0.max(at.0), most.1.max(at.1)));
    let scale = side / (most.0 - least.0).max(most.1 - least.1);
    let fit = |drawn: Vec<Vec<Point>>| {
        let place = |at: f64, least: f64, most: f64| 8.0 + (at - (least + most) / 2.0) * scale;
        let placed = |&(x, y): &Point| (place(x, least.0, most.0), place(y, least.1, most.1));
        Form::Fill(drawn.iter().map(|contour| contour.iter().map(placed).collect()).collect())
    };
    let mut parts = vec![Part { form: fit(drawn.clone()), ink: 1.0 }];
    if icon == Icon::OpenCode {
        parts.push(Part { form: fit(contours(OPENCODE_INSIDE)), ink: 0.28 });
    }
    parts
}

/// The outlines of a path: what is inside an odd number of them is filled.
/// It knows the commands these use, M, L, H, V, C and Z, absolute and, in
/// small letters, from the point before.
fn contours(path: &str) -> Vec<Vec<Point>> {
    let mut all: Vec<Vec<Point>> = Vec::new();
    let mut at = (0.0, 0.0);
    let commands = path.char_indices().filter(|(_, c)| c.is_ascii_alphabetic()).map(|(index, _)| index);
    let ends = commands.clone().skip(1).chain([path.len()]);
    for (from, to) in commands.zip(ends) {
        let command = path.as_bytes()[from];
        let values: Vec<f64> = path[from + 1..to].split_ascii_whitespace().filter_map(|number| number.parse().ok()).collect();
        let near = command.is_ascii_lowercase();
        let add = |at: Point, by: Point| if near { (at.0 + by.0, at.1 + by.1) } else { by };
        match command.to_ascii_uppercase() {
            b'M' => {
                for (n, by) in values.as_chunks::<2>().0.iter().enumerate() {
                    at = add(at, (by[0], by[1]));
                    if n == 0 {
                        all.push(vec![]);
                    }
                    all.last_mut().expect("a contour was begun").push(at);
                }
                continue;
            }
            b'Z' => {
                at = all.last().and_then(|contour| contour.first()).copied().unwrap_or(at);
                continue;
            }
            _ => {}
        }
        let Some(contour) = all.last_mut() else { continue };
        match command.to_ascii_uppercase() {
            b'L' => {
                for by in values.as_chunks::<2>().0 {
                    at = add(at, (by[0], by[1]));
                    contour.push(at);
                }
            }
            b'H' => {
                for &x in &values {
                    at.0 = if near { at.0 + x } else { x };
                    contour.push(at);
                }
            }
            b'V' => {
                for &y in &values {
                    at.1 = if near { at.1 + y } else { y };
                    contour.push(at);
                }
            }
            b'C' => {
                for by in values.as_chunks::<6>().0 {
                    let [b, c, d] = [0, 2, 4].map(|n| add(at, (by[n], by[n + 1])));
                    // Small as they are drawn, every third point of it will do.
                    contour.extend(curve(at, b, c, d).into_iter().skip(3).step_by(3));
                    at = d;
                }
            }
            _ => {}
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_drawn_from_the_point_before_or_from_the_corner() {
        let far = contours("M1 1H5V5L1 5ZM2 2H3V3Z");
        assert_eq!(far, [vec![(1.0, 1.0), (5.0, 1.0), (5.0, 5.0), (1.0, 5.0)], vec![(2.0, 2.0), (3.0, 2.0), (3.0, 3.0)]]);
        // After its end a path goes on from where it began.
        let near = contours("m1 1h4v4l-4 0zm1 1h1v1z");
        assert_eq!(near, far);
        // A pair after the first of M is a line.
        assert_eq!(contours("m1 1 2 0 0 2"), [vec![(1.0, 1.0), (3.0, 1.0), (3.0, 3.0)]]);
        let curved = contours("M0 0c0 4 4 8 8 8");
        assert_eq!((curved[0].len(), curved[0][4]), (5, (8.0, 8.0)));
    }

    #[test]
    fn every_number_of_a_path_is_read() {
        for path in [CLAUDE, OPENAI, PI, OPENCODE, OPENCODE_INSIDE, ANTIGRAVITY] {
            let words = path.split(|c: char| c.is_ascii_alphabetic() || c.is_ascii_whitespace()).filter(|word| !word.is_empty());
            for word in words {
                assert!(word.parse::<f64>().is_ok(), "{word}");
            }
            assert!(contours(path).iter().all(|contour| contour.len() > 2));
        }
    }
}
