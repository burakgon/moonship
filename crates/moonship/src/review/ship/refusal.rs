//! What a hook printed when it refused a commit. It is kept on the computer
//! with the folder, readable by its user alone, until a commit there is
//! made: the window asks for it to show it and to hand it to an agent.
use crate::runtime::Runtime;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

/// The most of it that is kept and told.
const MOST: usize = 32 << 10;

fn place(root: &str) -> PathBuf {
    named("refused", root)
}

fn named(kind: &str, root: &str) -> PathBuf {
    let digest: String = crate::sys::sha256(root.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect();
    Runtime::locate().dir.join(format!("{kind}-{digest}"))
}

pub(super) fn keep(root: &str, said: &str) {
    write(place(root), said);
}

/// A pause of this checkout where Git was stopped at its time limit as it
/// went on, by what its files were then: kept as a refused commit's words
/// are, and asked whether the pause is still that one.
pub(super) fn cut(root: &str, pause: &str) {
    write(named("cut", root), pause);
}

pub(super) fn was_cut(root: &str, pause: &str) -> bool {
    let mut text = String::new();
    fs::File::open(named("cut", root)).and_then(|file| file.take(256).read_to_string(&mut text)).is_ok() && text == pause
}

pub(super) fn uncut(root: &str) {
    let _ = fs::remove_file(named("cut", root));
}

fn write(path: PathBuf, said: &str) {
    let runtime = Runtime::locate();
    if runtime.ensure_private().is_err() {
        return;
    }
    let _ = fs::remove_file(&path);
    if let Ok(mut file) = fs::File::options().write(true).create_new(true).mode(0o600).open(&path) {
        let _ = file.write_all(said.as_bytes());
    }
}

pub(super) fn forget(root: &str) {
    let _ = fs::remove_file(place(root));
}

/// What the last refused commit in this checkout was told, if it is still
/// the last word.
pub(crate) fn refused(root: &str) -> Option<String> {
    let mut text = String::new();
    fs::File::open(place(root)).ok()?.take(MOST as u64).read_to_string(&mut text).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

/// Text as a person reads it: no colours or cursor moves of a terminal, no
/// other control characters but the line's end and the tab.
pub(super) fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => {
                // CSI: ESC [ ... final byte in @..~; OSC: ESC ] ... BEL or ST.
                match chars.peek() {
                    Some('[') => {
                        chars.next();
                        while let Some(&next) = chars.peek() {
                            chars.next();
                            if ('@'..='~').contains(&next) {
                                break;
                            }
                        }
                    }
                    Some(']') => {
                        while let Some(next) = chars.next() {
                            if next == '\u{7}' || next == '\u{1b}' && chars.peek() == Some(&'\\') {
                                chars.next_if_eq(&'\\');
                                break;
                            }
                        }
                    }
                    _ => {
                        chars.next();
                    }
                }
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\r' => out.push('\n'),
            '\n' | '\t' => out.push(c),
            c if c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') => {}
            c => out.push(c),
        }
    }
    out.trim_end().to_owned()
}
