//! A device's screen lies over all that the window draws, being another
//! program's picture. What the window drew over it is found here, to be cut
//! out of it: a menu, a question, a page; and what dims all, to dim it too.
use crate::app::renderer::Mark;
use crate::app::sidebar::Rect;
use desktop::glass::Place;

/// How a screen stands in a frame.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Seen {
    pub at: Rect,
    pub cuts: Vec<Place>,
    pub shade: Option<[u8; 4]>,
}

/// Where the screen stands among `over`, all that a frame draws over the
/// window's views, in its order: none where it does not, or where something
/// lies over all of it.
pub(super) fn seen(over: &[Mark<'_>]) -> Option<Seen> {
    let mut clip: Option<Rect> = None;
    let mut seen: Option<Seen> = None;
    for mark in over {
        match *mark {
            Mark::Clip(to) => clip = to,
            Mark::Glass { x, y, width, height } => {
                seen = Some(Seen { at: Rect { x, y, width: width.into(), height: height.into() }, cuts: Vec::new(), shade: None });
            }
            Mark::Rect { x, y, width, height, radius, color } if color[3] > 0 => {
                let Some(now) = &mut seen else { continue };
                let all = Rect { x, y, width: width.into(), height: height.into() };
                let r = clip.map_or(all, |clip| all.within(clip));
                let on = r.within(now.at);
                if on.width <= 0 || on.height <= 0 {
                    continue;
                }
                let whole = on == now.at && holds(all, f64::from(radius), now.at);
                if color[3] < 0xff {
                    // What is dim over a part of it is the light of a row in
                    // a menu, whose own ground is cut out.
                    if whole {
                        now.shade = Some(blend(now.shade, color));
                    }
                    continue;
                }
                if whole {
                    return None;
                }
                // Cut by a list it stands in, it has no round corners there.
                let round = if r == all { f64::from(radius) } else { 0. };
                let cut = Place { x: r.x.into(), y: r.y.into(), width: r.width.into(), height: r.height.into(), round };
                if !now.cuts.iter().any(|one| inside(&cut, one)) {
                    now.cuts.retain(|one| !inside(one, &cut));
                    now.cuts.push(cut);
                }
            }
            Mark::Picture { x, y, width, height, .. } => {
                let Some(now) = &mut seen else { continue };
                let r = Rect { x, y, width: width.into(), height: height.into() };
                let r = clip.map_or(r, |clip| r.within(clip));
                let on = r.within(now.at);
                let cut = Place { x: on.x.into(), y: on.y.into(), width: on.width.into(), height: on.height.into(), round: 0. };
                if on.width > 0 && on.height > 0 && !now.cuts.iter().any(|one| inside(&cut, one)) {
                    now.cuts.push(cut);
                }
            }
            _ => {}
        }
    }
    seen
}

/// Whether a rectangle so round has nothing of `r` outside it: its corners
/// lie past those of `r`.
fn holds(all: Rect, round: f64, r: Rect) -> bool {
    let near = |a: i32, b: i32| f64::from(b - a) >= round * 0.3;
    let level = |a: i32, b: i32| b >= a;
    let (right, foot) = ((r.x + r.width, all.x + all.width), (r.y + r.height, all.y + all.height));
    let (sides, ends) = ((near(all.x, r.x), near(right.0, right.1)), (near(all.y, r.y), near(foot.0, foot.1)));
    level(all.x, r.x) && level(right.0, right.1) && level(all.y, r.y) && level(foot.0, foot.1) && (round == 0. || sides.0 && sides.1 || ends.0 && ends.1)
}

fn inside(one: &Place, of: &Place) -> bool {
    // Within its rounded corners, near enough for what stands in a card.
    let slack = if one.round >= of.round { 0. } else { of.round * 0.3 };
    let edge = |near: f64| near >= slack || slack == 0. && near >= 0.;
    let (left, top) = (one.x - of.x, one.y - of.y);
    let (right, foot) = (of.x + of.width - one.x - one.width, of.y + of.height - one.y - one.height);
    left >= 0. && top >= 0. && right >= 0. && foot >= 0. && (edge(left) && edge(right) || edge(top) && edge(foot))
}

/// One color over another, as one.
fn blend(under: Option<[u8; 4]>, over: [u8; 4]) -> [u8; 4] {
    let Some(under) = under else { return over };
    let (a, b) = (f64::from(over[3]) / 255., f64::from(under[3]) / 255.);
    let all = a + b * (1. - a);
    let part = |i: usize| ((f64::from(over[i]) * a + f64::from(under[i]) * b * (1. - a)) / all.max(1e-6)).round() as u8;
    [part(0), part(1), part(2), (all * 255.).round() as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLASS: Mark<'static> = Mark::Glass { x: 100, y: 100, width: 200, height: 400 };

    fn rect(x: i32, y: i32, width: u16, height: u16, radius: u16, alpha: u8) -> Mark<'static> {
        Mark::Rect { x, y, width, height, radius, color: [10, 20, 30, alpha] }
    }

    #[test]
    fn what_is_drawn_later_over_a_screen_is_cut_out_of_it_once() {
        let menu = rect(250, 200, 200, 100, 10, 255);
        // Its rows light up inside it, and what was drawn before lies under.
        let over = [rect(0, 0, 900, 900, 0, 255), GLASS, menu.clone(), rect(254, 204, 192, 28, 6, 255), rect(254, 204, 192, 28, 6, 40), rect(10, 10, 20, 20, 0, 255)];
        let seen = seen(&over).unwrap();
        assert_eq!(seen.at, Rect { x: 100, y: 100, width: 200, height: 400 });
        assert_eq!(seen.cuts, [Place { x: 250., y: 200., width: 200., height: 100., round: 10. }]);
        assert_eq!(seen.shade, None);
        assert_eq!(super::seen(&[menu]), None, "no screen at all");
    }

    #[test]
    fn what_dims_the_window_dims_the_screen_and_a_page_over_all_of_it_hides_it() {
        let dims = rect(0, 0, 900, 900, 0, 128);
        let one = seen(&[GLASS, dims.clone()]).unwrap();
        assert_eq!(one.shade, Some([10, 20, 30, 128]));
        assert_eq!(seen(&[GLASS, dims.clone(), dims.clone()]).unwrap().shade, Some([10, 20, 30, 192]));
        assert_eq!(seen(&[GLASS, rect(0, 0, 900, 900, 0, 255)]), None);
        assert_eq!(seen(&[GLASS, rect(98, 90, 204, 420, 12, 255)]), None, "its corners lie past those of the screen");
        assert!(seen(&[GLASS, rect(100, 100, 200, 400, 40, 255)]).is_some(), "what is seen at its corners");
        // A list ends where its clip does.
        let clipped = [GLASS, Mark::Clip(Some(Rect { x: 0, y: 0, width: 150, height: 150 })), rect(0, 0, 900, 900, 8, 255), Mark::Clip(None)];
        assert_eq!(seen(&clipped).unwrap().cuts, [Place { x: 0., y: 0., width: 150., height: 150., round: 0. }]);
    }
}
