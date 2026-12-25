//! A picture that goes to the clipboard, in the bytes of a PNG, which every
//! program takes. One that is no PNG is made one on a thread of its own.

use super::Viewer;
use desktop::window::View;
use std::sync::{Arc, mpsc};

/// The most pixels of a picture made a PNG.
const MOST: usize = 64 << 20;
const NOT_COPIED: &str = "This picture can’t be copied.";

/// One that is being made.
pub(super) type Copying = Option<mpsc::Receiver<Result<Vec<u8>, String>>>;

/// A picture as it is seen, made a PNG.
fn as_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let (width, height, pixels) = desktop::png::render(bytes, MOST)?;
    let (width, height, pixels) = crate::app::talk::pictures::upright(width, height, pixels, crate::chat::pictures::way(bytes));
    desktop::png::encode(width, height, &pixels)
}

impl Viewer {
    /// Copies a picture, given as its file has it. Of two asked for one
    /// after the other the last is copied.
    pub(super) fn copy_picture(&mut self, view: View, bytes: Arc<Vec<u8>>) {
        self.copying = None;
        if bytes.starts_with(b"\x89PNG") {
            return self.picture_made(view, view.set_pasteboard_picture(&bytes));
        }
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let making = std::thread::Builder::new().name("copy-picture".into()).spawn(move || {
            if tx.send(as_png(&bytes)).is_ok() {
                waker.wake();
            }
        });
        match making {
            Ok(_) => self.copying = Some(rx),
            Err(reason) => self.picture_made(view, Err(reason.to_string())),
        }
    }

    /// Takes the picture that was being made, once it is.
    pub(super) fn tend_copying(&mut self, view: View) {
        let Some(copying) = &self.copying else { return };
        let made = match copying.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("it was not made".to_owned()),
            Ok(made) => made,
        };
        self.copying = None;
        self.picture_made(view, made.and_then(|png| view.set_pasteboard_picture(&png)));
    }

    fn picture_made(&mut self, view: View, made: Result<(), String>) {
        if let Err(reason) = made {
            eprintln!("moonship: a picture was not copied: {reason}");
            self.tell_failure(view, NOT_COPIED);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_picture_is_copied_as_it_is_seen() {
        // Four pixels: red, a green half seen through, blue, nothing.
        let pixels = [255, 0, 0, 255, 0, 128, 0, 128, 0, 0, 255, 255, 0, 0, 0, 0];
        let png = desktop::png::encode(2, 2, &pixels).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        let (width, height, back) = desktop::png::render(&png, 100).unwrap();
        assert_eq!((width, height), (2, 2));
        assert!(back.iter().zip(&pixels).all(|(a, b)| a.abs_diff(*b) <= 1), "{back:?}");
        assert_eq!(super::as_png(&png).map(|again| again.starts_with(b"\x89PNG")), Ok(true));
        assert!(super::as_png(b"not a picture").is_err());
        assert!(desktop::png::encode(2, 3, &pixels).is_err());
    }
}
