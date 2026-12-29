//! A file over a field, looked at before it goes: one of the chat's own
//! folder in Files, another text of this computer in the system's text
//! editor, a document or a recording in the program that shows it. What the
//! system might run, and what no program is known to show, is shown in its
//! folder: nothing is ever run from here. Of a ZIP the names of what is in it
//! are shown, and nothing is unpacked. And the files that go otherwise
//! than as themselves: one that is there already, one that is too large, a
//! folder.

use super::mentions;
use super::named::in_time;
use super::view::{Talk, Want};
use crate::app::attached::{self, File};
use crate::uploads::{FILE_MAX, MOST};
use std::path::Path;

/// How a file of this computer is shown to who looks at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// In the program that is there for such files.
    Document,
    Text,
    /// Of a ZIP the names of what is in it.
    Names,
    InFolder,
}

/// Kinds that a program of the system shows and none runs.
const DOCUMENTS: [&str; 38] = [
    "pdf", "png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "tif", "tiff", "bmp", "avif", "mp4", "m4v", "mov", "webm", "mp3", "m4a", "aac", "wav", "aif", "aiff", "flac", "ogg", "rtf", "doc", "docx", "xls",
    "xlsx", "ppt", "pptx", "pages", "numbers", "key", "odt", "ods", "odp", "epub",
];

/// So much of a file says whether it is text.
const HEAD: usize = 32 << 10;

fn look_of(name: &str, head: &[u8]) -> Look {
    let kind = name.rsplit_once('.').map(|(_, kind)| kind.to_ascii_lowercase()).unwrap_or_default();
    // What was read may end within a letter.
    let letters = std::str::from_utf8(head).map_or_else(|why| why.error_len().is_none(), |_| true);
    let text = letters && !head.contains(&0);
    // A key is no presentation, though both are called so.
    let is = DOCUMENTS.contains(&kind.as_str()) && !(text && ["key", "pages", "numbers"].contains(&kind.as_str()));
    match () {
        () if is => Look::Document,
        () if text => Look::Text,
        () if kind == "zip" && head.starts_with(b"PK") => Look::Names,
        () => Look::InFolder,
    }
}

/// How the file at `path` is shown, looked at for a moment; or why it cannot
/// be.
pub fn look(path: &str) -> Result<Look, String> {
    use std::io::Read;
    let name = Path::new(path).file_name().map_or_else(|| path.to_owned(), |name| name.to_string_lossy().into_owned());
    let (at, called) = (path.to_owned(), name.clone());
    let found = in_time(move || {
        if !std::fs::metadata(&at).is_ok_and(|meta| meta.is_file()) {
            return None;
        }
        let mut head = Vec::with_capacity(HEAD);
        let read = std::fs::File::open(&at).and_then(|file| file.take(HEAD as u64).read_to_end(&mut head));
        Some(if read.is_ok() { look_of(&called, &head) } else { Look::InFolder })
    });
    match found {
        None => Err(format!("{name} could not be reached: its disk does not answer.")),
        Some(None) => Err(format!("{name} is no longer there.")),
        Some(Some(look)) => Ok(look),
    }
}

/// The list of what the ZIP at `path` holds, in a file to be read as text:
/// none where it is no ZIP, or its disk does not answer.
pub fn names_in(path: &str) -> Option<String> {
    let path = std::path::PathBuf::from(path);
    in_time(move || crate::app::zipped::listed(&path)).flatten()
}

impl Talk {
    /// Looks at file `n` of the field before it goes.
    pub(super) fn look_at_file(&mut self, n: usize) {
        let Some(file) = self.composer.files.get(n) else { return };
        let path = file.own().display().to_string();
        // One on the chat's computer, or of the chat's folder, opens as one
        // that is named in the conversation does.
        if file.there || self.inside(&path).is_some() {
            return self.press_file(&path, 1);
        }
        match look(&path) {
            Ok(Look::Document) => self.wants.push(Want::Read(path)),
            Ok(Look::Text) => self.wants.push(Want::Text(path)),
            Ok(Look::Names) => self.wants.push(names_in(&path).map_or(Want::Show(path), Want::Text)),
            Ok(Look::InFolder) => self.wants.push(Want::Show(path)),
            Err(why) => self.composer.warning = Some(why),
        }
    }

    /// One that is put in once more: it goes once. It has its place among the
    /// words now where it had none, and one that did not get there is sent
    /// anew.
    pub(super) fn file_again(&mut self, n: usize, placed: bool) {
        if self.composer.files[n].failed.is_some() {
            self.try_file(n);
        } else if !(placed && self.composer.place_file_at(n)) {
            self.composer.warning = Some(attached::goes_already(&self.composer.files[n]));
        }
    }

    /// Whether a file goes by its path instead of itself, which is said: the
    /// agent works on this computer and reads it where it is.
    pub(super) fn by_its_path(&mut self, file: &File) -> bool {
        let why = match () {
            () if self.route.remote() => return false,
            () if file.bytes > FILE_MAX => format!("{} is larger than {} MB: it goes by its path, and the agent reads it where it is.", file.name, FILE_MAX >> 20),
            () if self.composer.files.len() >= MOST => format!("A message takes at most {MOST} files: {} goes by its path, and the agent reads it where it is.", file.name),
            () => return false,
        };
        self.insert(&format!("{} ", quoted(&file.own().display().to_string())));
        self.composer.warning = Some(why);
        true
    }

    /// A folder of this computer, named in the words: from the chat's folder
    /// where it is in it.
    pub(super) fn name_folder(&mut self, path: &str) {
        let way = self.inside(path).unwrap_or(path).trim_end_matches('/').to_owned();
        self.insert(&format!("{} ", mentions::at(if way.is_empty() { path } else { &way })));
    }
}

/// A path as a word of a message.
fn quoted(path: &str) -> String {
    if path.contains(char::is_whitespace) { format!("\"{path}\"") } else { path.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A document opens in its program and a text as text, whatever it is
    /// called; what would be run, and what nobody is known to show, is shown
    /// where it lies.
    #[test]
    fn a_file_is_shown_by_what_it_is_and_never_run() {
        let text = "Ölçüm: 12 ms\n".as_bytes();
        for (name, head, look) in [
            ("report.PDF", &b"%PDF-1.7\0"[..], Look::Document),
            ("talk.mov", b"\0\0\0\x14ftyp", Look::Document),
            ("notes.txt", text, Look::Text),
            ("build.command", b"#!/bin/sh\n", Look::Text),
            ("Makefile", b"all:\n", Look::Text),
            ("page.html", b"<script>", Look::Text),
            ("empty", b"", Look::Text),
            ("cut.md", &text[..1], Look::Text),
            ("orbit.key", b"-----BEGIN", Look::Text),
            ("orbit.key", b"PK\x03\x04\0", Look::Document),
            ("tool", b"\xcf\xfa\xed\xfe\0", Look::InFolder),
            ("setup.pkg", b"xar!\0", Look::InFolder),
            ("all.zip", b"PK\x03\x04\0", Look::Names),
            ("all.ZIP", b"\x7fELF\0", Look::InFolder),
            ("old.txt", b"\xff\xfeO\0l\0d\0", Look::InFolder),
        ] {
            assert_eq!(look_of(name, head), look, "{name}");
        }
        assert_eq!(look("/nowhere/orbit.txt"), Err("orbit.txt is no longer there.".into()));
        assert_eq!(look("/"), Err("/ is no longer there.".into()));
    }
}
