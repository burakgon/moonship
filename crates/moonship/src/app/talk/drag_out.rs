//! A picture, a film or the card of a file is dragged out of the chat, to a file
//! manager or another application (0.54): a copy goes there. A picture of
//! another computer goes as it was shown here; a file that is there alone
//! stays, as it is not here to be given.

use super::feed::Act;
use super::films::Part;
use super::view::{Hit, Talk, Want};

/// How far the pointer goes before a press is a drag, in points.
const FAR: f64 = 5.;

impl Talk {
    /// The pointer went to a place with the button down: whether what it was
    /// pressed on is dragged out from now on.
    pub(super) fn drags_out(&mut self, scale: f64, x: f64, y: f64) -> bool {
        if !matches!(self.pressed, Some(Hit::Picture(..) | Hit::Film(_, _, Part::Play) | Hit::File(..) | Hit::Act(Act::File(..)))) {
            return false;
        }
        let from = *self.drag_from.get_or_insert((x, y));
        if (x - from.0).hypot(y - from.1) < FAR * scale {
            return false;
        }
        let Some(pressed) = self.pressed.take() else { return false };
        self.drag_from = None;
        if let Some(path) = self.file_for(&pressed) {
            self.wants.push(Want::DragOut(vec![path]));
        }
        true
    }

    /// The file on this computer that is what was pressed.
    fn file_for(&mut self, pressed: &Hit) -> Option<String> {
        let here = |path: String| {
            let of = path.clone();
            let there = std::path::Path::new(&path).is_absolute() && super::named::in_time(move || std::path::Path::new(&of).exists()) == Some(true);
            there.then_some(path)
        };
        let own = !self.route.remote();
        match pressed {
            Hit::Picture(id, n) => {
                if let Some(path) = self.picture_path(id, *n).filter(|_| own).and_then(here) {
                    return Some(path);
                }
                let name = self.conv.get(id).and_then(|item| super::feed::pictures(item).into_iter().find(|one| one.n == *n)).map(|one| one.name).unwrap_or_default();
                let bytes = self.pictures.bytes(id, *n)?;
                super::pictures::kept(&name, &bytes).ok().map(|path| path.to_string_lossy().into_owned())
            }
            Hit::Film(id, n, _) => self.film_file(id, *n).and_then(here),
            Hit::File(path, _) if own => here(self.file_named(path).0),
            Hit::Act(Act::File(turn, n)) if own => {
                let path = self.file_of_turn(turn, *n).filter(|(_, there)| *there)?.0;
                here(self.file_named(&path).0)
            }
            _ => None,
        }
    }
}
