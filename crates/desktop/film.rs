//! What a film or a sound that is played says of itself, the same on the Mac
//! and on Linux, and how large its pictures are made.

/// Where it is now, in seconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub at: f64,
    /// All of it: 0 until that is known.
    pub long: f64,
    pub plays: bool,
    /// It stands at its end.
    pub ended: bool,
    /// It was read far enough to be played.
    pub ready: bool,
    /// Why it cannot be played here.
    pub failed: Option<String>,
}

/// The pixels of a film's pictures, `wide` by `high` of its own, where no more
/// than `most` are wanted each way: in its shape, and never more than it has.
pub fn within((wide, high): (f64, f64), most: (usize, usize)) -> (usize, usize) {
    if wide < 1. || high < 1. {
        return (most.0.max(1), most.1.max(1));
    }
    let by = (most.0 as f64 / wide).min(most.1 as f64 / high).min(1.);
    (((wide * by).round() as usize).max(1), ((high * by).round() as usize).max(1))
}

#[cfg(test)]
#[test]
fn the_pictures_of_a_film_keep_its_shape_and_are_no_larger_than_it_is() {
    assert_eq!(within((1920., 1080.), (960, 960)), (960, 540));
    assert_eq!(within((1080., 1920.), (960, 640)), (360, 640));
    assert_eq!(within((320., 240.), (960, 640)), (320, 240));
    assert_eq!(within((0., 0.), (960, 540)), (960, 540));
}
