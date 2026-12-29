//! A film played by the system's own: a second of red and a second of blue,
//! with no sound in it.
use std::cell::RefCell;
use std::path::PathBuf;

use desktop::film::{self, Film};
use desktop::window::WebPicture;

use super::until;

pub const CASES: &[(&str, fn())] = &[
    ("a_film_gives_its_pictures_and_goes_where_it_is_sent", a_film_gives_its_pictures_and_goes_where_it_is_sent),
    ("what_is_no_film_says_so", what_is_no_film_says_so),
];

/// The kind that the parts every such computer has can play.
const KIND: (&str, &str) = if cfg!(target_os = "macos") { ("film.mp4", "video/mp4") } else { ("film.webm", "video/webm") };

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/windows/films").join(name)
}

/// Its next picture, and the colour in the middle of it.
fn next(film: &Film) -> (WebPicture, [u8; 4]) {
    let came = RefCell::new(None);
    until(|| {
        film.now();
        came.replace(film.picture());
        came.borrow().is_some()
    });
    let picture = came.into_inner().unwrap_or_else(|| panic!("no picture: {:?}", film.now()));
    let middle = (picture.height / 2 * picture.width + picture.width / 2) * 4;
    let color = picture.pixels[middle..][..4].try_into().unwrap();
    (picture, color)
}

fn is(color: [u8; 4], what: usize) -> bool {
    color[3] == 255 && (0..3).all(|k| if k == what { color[k] > 180 } else { color[k] < 90 })
}

fn a_film_gives_its_pictures_and_goes_where_it_is_sent() {
    // A computer can be without what plays: the file opens elsewhere then.
    if !film::plays(KIND.1) {
        return println!("nothing here plays {}", KIND.1);
    }
    let film = Film::open(&file(KIND.0), (32, 32)).unwrap();
    film.mute(true);
    assert!(until(|| film.now().ready), "{:?}", film.now());
    let now = film.now();
    assert!((now.long - 2.).abs() < 0.15 && now.at < 0.1 && !now.plays && !now.ended && now.failed.is_none(), "{now:?}");
    let (first, color) = next(&film);
    // In its own shape, and no larger than was asked for.
    assert_eq!((first.width, first.height), (32, 24));
    assert!(is(color, 0), "{color:?}");
    film.seek(1.5);
    let color = next(&film).1;
    assert!(is(color, 2), "{color:?}");
    assert!((film.now().at - 1.5).abs() < 0.15, "{:?}", film.now());
    // It plays to its end, and stands there.
    film.play(true);
    assert!(until(|| film.now().ended), "{:?}", film.now());
    let now = film.now();
    assert!(!now.plays && now.at + 0.1 > now.long, "{now:?}");
    film.seek(0.2);
    assert!(until(|| !film.now().ended && film.now().at < 0.5), "{:?}", film.now());
    let color = next(&film).1;
    assert!(is(color, 0), "{color:?}");
}

fn what_is_no_film_says_so() {
    if !film::plays(KIND.1) {
        return;
    }
    let film = Film::open(&file("../film.rs"), (32, 32)).unwrap();
    film.mute(true);
    assert!(until(|| film.now().failed.is_some()), "{:?}", film.now());
    assert!(!film.now().ready && film.picture().is_none());
}
