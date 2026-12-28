//! A picture that goes to the clipboard, in the bytes of a PNG, which every
//! program takes. One that is no PNG is made one on a thread of its own, and
//! so is that of a table of a chat. And one that is kept as a file, where the
//! system's own panel asks to.

use super::Viewer;
use crate::app::talk;
use desktop::window::View;
use std::io::Write as _;
use std::path::Path;
use std::sync::{Arc, mpsc};

/// The most pixels of a picture made a PNG.
const MOST: usize = 64 << 20;
const NOT_COPIED: &str = "This picture can’t be copied.";

/// One that is being made, and whether it says so once it is copied: what was
/// pressed for it is gone by then.
pub(super) type Copying = Option<(mpsc::Receiver<Result<Vec<u8>, String>>, bool)>;

/// One whose place is asked for in the system's panel, or that is written
/// there: what became of that, by the file's name.
pub(super) enum Saving {
    Asks(Arc<Vec<u8>>),
    Writes(String, mpsc::Receiver<std::io::Result<()>>),
}

/// A picture as it is seen, made a PNG.
fn as_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let (width, height, pixels) = desktop::png::render(bytes, MOST)?;
    let (width, height, pixels) = crate::app::talk::pictures::upright(width, height, pixels, crate::chat::pictures::way(bytes));
    desktop::png::encode(width, height, &pixels)
}

/// Writes a picture where the person said. Right there and not beside it
/// first: on a Mac the panel gives leave for that file alone, and the system
/// would ask for the folder. One that comes to no end is not left there.
fn write_out(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes).inspect_err(|_| _ = std::fs::remove_file(path))
}

/// Why a file could not be written, in words.
fn plain(reason: &std::io::Error) -> String {
    match reason.kind() {
        std::io::ErrorKind::PermissionDenied => "it may not be written there.".into(),
        std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => "the disk is full.".into(),
        std::io::ErrorKind::ReadOnlyFilesystem => "the disk can only be read.".into(),
        std::io::ErrorKind::NotFound => "its folder is no longer there.".into(),
        _ => reason.to_string(),
    }
}

impl Viewer {
    /// Copies a picture, given as its file has it. Of two asked for one
    /// after the other the last is copied.
    pub(super) fn copy_picture(&mut self, view: View, bytes: Arc<Vec<u8>>) {
        self.copying = None;
        if bytes.starts_with(b"\x89PNG") {
            return self.picture_made(view, view.set_pasteboard_picture(&bytes));
        }
        self.make_picture(view, false, move || as_png(&bytes));
    }

    /// Copies a table of a chat as the picture of it, in the chat's colours.
    pub(super) fn copy_table(&mut self, view: View, table: &talk::Table) {
        let (list, ground) = (table.picture(&self.theme), self.theme.background);
        self.make_picture(view, true, move || talk::png_of(&list, ground));
    }

    fn make_picture(&mut self, view: View, says: bool, make: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let making = std::thread::Builder::new().name("copy-picture".into()).spawn(move || {
            if tx.send(make()).is_ok() {
                waker.wake();
            }
        });
        match making {
            Ok(_) => self.copying = Some((rx, says)),
            Err(reason) => self.picture_made(view, Err(reason.to_string())),
        }
    }

    /// Takes the picture that was being made, once it is.
    pub(super) fn tend_copying(&mut self, view: View) {
        let Some((copying, says)) = &self.copying else { return };
        let says = *says;
        let made = match copying.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("it was not made".to_owned()),
            Ok(made) => made,
        };
        self.copying = None;
        let made = made.and_then(|png| view.set_pasteboard_picture(&png));
        if says && made.is_ok() {
            self.say_copied(view, Ok(()));
        }
        self.picture_made(view, made);
    }

    /// Asks where a picture is to be kept, called `name`, as its file has it.
    pub(super) fn save_picture(&mut self, view: View, name: &str, bytes: Arc<Vec<u8>>) {
        let name = crate::app::talk::pictures::file_name(name, &bytes);
        self.save_file(view, &name, bytes);
    }

    /// Asks where a file called `name` is to be kept.
    pub(super) fn save_file(&mut self, view: View, name: &str, bytes: Arc<Vec<u8>>) {
        self.saving = Some(Saving::Asks(bytes));
        if self.control {
            self.links_opened.push(format!("save {name}"));
        } else if let Err(reason) = view.choose_place(name) {
            self.saving = None;
            self.tell_failure(view, &format!("{name} could not be saved: {reason}"));
        }
    }

    /// Writes it where the panel was told to, which asked by itself before
    /// another is written over.
    pub(super) fn place_chosen(&mut self, view: View, path: Option<String>) {
        let Some(Saving::Asks(bytes)) = self.saving.take_if(|saving| matches!(saving, Saving::Asks(_))) else { return };
        let Some(path) = path else { return };
        let name = path.rsplit('/').next().unwrap_or_default().to_owned();
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        // A disk on a network may take a while.
        let writing = std::thread::Builder::new().name("save-picture".into()).spawn(move || {
            if tx.send(write_out(Path::new(&path), &bytes)).is_ok() {
                waker.wake();
            }
        });
        match writing {
            Ok(_) => self.saving = Some(Saving::Writes(name, rx)),
            Err(reason) => self.tell_failure(view, &format!("{name} could not be saved: {reason}")),
        }
    }

    /// Says where one could not be written, once that is known.
    pub(super) fn tend_saving(&mut self, view: View) {
        let Some(Saving::Writes(name, writing)) = &self.saving else { return };
        let written = match writing.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(std::io::ErrorKind::Interrupted.into()),
            Ok(written) => written,
        };
        if let Err(reason) = written {
            let says = format!("{name} could not be saved: {}", plain(&reason));
            self.saving = None;
            return self.tell_failure(view, &says);
        }
        self.saving = None;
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
