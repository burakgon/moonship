//! The pictures an answer shows, `![words](target)`, told so that a client has
//! each where it is written (0.52): of every one how its target is written
//! there (`as`), with what the picture is, or `why` there is none. They stand
//! before all else that an answer names, in their own order: their numbers
//! stay the same while the answer grows, and once one is there that was not.

use super::{BYTES_MAX, FROM, Facts, HEAD, J, LOOK_MOST, MOST, Seen, looked, measured, of_file, said};
use crate::app::talk::markdown::{self, Block, PICTURE, Span};
use crate::chat::paths::{Around, Steps, Worked, far, into};
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// How the target of a picture is written, and why there is none.
const AS: &str = "as";
const WHY: &str = "why";
/// Of each: no file is there; it is no picture, or none that is shown; it is
/// larger than those are; and it was not read in the time a chat has for it.
const GONE: &str = "gone";
const KIND: &str = "kind";
const LARGE: &str = "large";
const LATE: &str = "late";

/// Where the pictures of an answer are looked for: from the folder it was
/// said in, then from those that its agent worked in. `Around` tells of them,
/// and the journal of what is not in memory.
pub struct Said {
    pub folder: String,
    pub home: Option<String>,
    pub around: Option<(Around, Option<File>)>,
}

/// Goes over the spans of `blocks`, whatever they are in.
fn spans(blocks: &[Block], each: &mut dyn FnMut(&Span)) {
    for block in blocks {
        match block {
            Block::Paragraph(all) | Block::Heading(_, all) => all.iter().for_each(&mut *each),
            Block::Quote(blocks) | Block::Callout { blocks, .. } => spans(blocks, each),
            Block::Folded { title, blocks, .. } => {
                title.iter().for_each(&mut *each);
                spans(blocks, each);
            }
            Block::List { items, .. } => items.iter().for_each(|one| spans(&one.blocks, each)),
            Block::Notes(notes) => notes.iter().for_each(|note| spans(&note.blocks, each)),
            Block::Table { head, rows, .. } => head.iter().chain(rows.iter().flatten()).flatten().for_each(&mut *each),
            Block::Code { .. } | Block::Formula { .. } | Block::Rule | Block::Page(_) | Block::Pictures(_) => {}
        }
    }
}

/// Whether a target is that of a file which is a picture by its name.
fn file(target: &str) -> bool {
    let kind = target.rsplit_once('.').map(|(_, kind)| kind.to_ascii_lowercase());
    let picture = matches!(kind.as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp"));
    picture && !target.starts_with("//") && !target.contains('\0') && (!target.contains("://") || target.starts_with("file:///"))
}

/// The targets of the files that `text` shows as pictures, each once, in
/// their order: of one that is still `open` those that are written to their
/// end.
pub fn targets(text: &str, open: bool) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    if begins(text.as_bytes()) {
        spans(&markdown::parse(text, open), &mut |span| {
            let target = span.link.as_ref().filter(|target| span.style & PICTURE != 0 && file(target) && all.len() < MOST);
            all.extend(target.filter(|target| !all.contains(target)).cloned());
        });
    }
    all
}

/// Whether a picture may begin in `text`: `![words](target)`, or
/// `<img alt="words" src="target">`.
pub fn begins(text: &[u8]) -> bool {
    text.windows(2).enumerate().any(|(at, two)| two == b"![" || two[0] == b'<' && text.get(at + 1..at + 4).is_some_and(|name| name.eq_ignore_ascii_case(b"img")))
}

/// Whether the last `new` bytes of `text`, which still grows, may have ended
/// a picture.
pub fn ended(text: &str, new: usize) -> bool {
    let (text, from) = (text.as_bytes(), text.len().saturating_sub(new));
    text[from..].iter().any(|sign| matches!(sign, b')' | b'>')) && begins(&text[from.saturating_sub(4 << 10)..])
}

/// Whether a target begins at no root: at a folder that has to be found.
fn begins_nowhere(target: &str) -> bool {
    !target.starts_with('/') && !target.starts_with("~/") && !target.starts_with("file:///")
}

/// Whether where the agent worked is asked for one of `targets`.
pub fn seeks(targets: &[String]) -> bool {
    targets.iter().any(|target| begins_nowhere(target))
}

/// Where the file may be that `target` names from `folder`: as it is written,
/// and with what an address writes otherwise.
fn places(target: &str, folder: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let plain = crate::chat::path_of(&if target.starts_with("file:///") { target.to_owned() } else { format!("file://{target}") });
    let written = Some(target.to_owned()).filter(|target| *target != plain && !target.starts_with("file:///"));
    let whole = |path: String| into(folder, &path, home);
    written.into_iter().chain([plain]).map(whole).filter(|path| path.is_absolute() && !far(path)).collect()
}

/// What was found where a target leads.
enum Found {
    Picture(PathBuf, Seen, Facts),
    Not(&'static str),
}

/// What is at `path`: nothing to tell of where no file is.
fn at(path: PathBuf) -> Option<Found> {
    // Only a file of its own: never a device, a pipe or a folder.
    let meta = std::fs::metadata(&path).ok().filter(std::fs::Metadata::is_file)?;
    if meta.len() > BYTES_MAX as u64 {
        return Some(Found::Not(LARGE));
    }
    Some(match Seen::of(&path, &meta).zip(of_file(&path)) {
        Some((seen, facts)) => Found::Picture(path, seen, facts),
        None if beyond(&path) => Found::Not(LARGE),
        None => Found::Not(KIND),
    })
}

/// Whether the file at `path` is a picture, and only its sides are too long.
fn beyond(path: &Path) -> bool {
    let read = || {
        let file = File::open(path).ok()?;
        let mut head = vec![0; file.metadata().ok()?.len().min(HEAD) as usize];
        file.read_exact_at(&mut head, 0).ok()?;
        measured(&head)
    };
    read().is_some()
}

/// Looks for what each of `targets` leads to, in at most a moment, on a
/// thread of its own: a file on a mount that does not answer never holds the
/// chat.
fn look(targets: Vec<String>, from: Said) -> Vec<Found> {
    let count = targets.len();
    let (tell, heard) = std::sync::mpsc::channel();
    let look = move || {
        let home = from.home.as_deref().filter(|home| !home.is_empty()).map(Path::new);
        let folder = Path::new(&from.folder);
        let mut around = from.around;
        let mut worked: Option<Worked> = None;
        for target in &targets {
            let mut found = places(target, folder, home).into_iter().find_map(at);
            if found.is_none() && begins_nowhere(target) {
                let worked = worked.get_or_insert_with(|| {
                    let (around, journal) = around.take().unwrap_or_default();
                    Worked::of(&around, &mut Steps::new(journal), &from.folder, home)
                });
                found = worked.folders().iter().flat_map(|folder| places(target, folder, home)).find_map(at);
            }
            if tell.send(found.unwrap_or(Found::Not(GONE))).is_err() {
                return;
            }
        }
    };
    let until = Instant::now() + LOOK_MOST;
    let mut all: Vec<Found> = Vec::with_capacity(count);
    if std::thread::Builder::new().name("chat-shown-pictures".into()).spawn(look).is_ok() {
        while all.len() < count
            && let Ok(found) = heard.recv_timeout(until.saturating_duration_since(Instant::now()))
        {
            all.push(found);
        }
    }
    all.resize_with(count, || Found::Not(LATE));
    all
}

/// The pictures of an item: what is told of each, and which file it is, for
/// the program alone: `true` for one that it has already.
#[derive(Debug, Clone, Default)]
pub struct Told {
    pub pictures: Vec<J>,
    pub files: Vec<J>,
}

impl Told {
    /// What an item was given before, whose files the program has.
    pub fn had(pictures: &[J]) -> Told {
        Told { pictures: pictures.to_vec(), files: pictures.iter().map(|one| if one.num("w").is_some() { J::Bool(true) } else { J::Null }).collect() }
    }

    /// Gives them to an item; `fresh` where they are of just now, and their
    /// agent may write the next over them.
    pub fn give(self, item: &mut J, fresh: bool) {
        if !self.pictures.is_empty() {
            item.set(FROM, J::obj().with("files", J::Arr(self.files)).with("fresh", fresh));
            item.set("pictures", J::Arr(self.pictures));
        }
    }

    /// Adds what else an answer names, the files at `paths`: those that are
    /// pictures, each once.
    pub fn also(&mut self, paths: &[PathBuf]) {
        let shown: Vec<PathBuf> = self.pictures.iter().filter_map(|one| one.str("file")).map(PathBuf::from).collect();
        let paths: Vec<PathBuf> = paths.iter().filter(|path| !shown.contains(path)).cloned().collect();
        for (path, seen, facts) in looked(&paths, None).into_iter().take(MOST.saturating_sub(self.pictures.len())) {
            self.pictures.push(said(facts, seen.len as usize).with("file", path.display().to_string()));
            self.files.push(seen.j());
        }
    }

    /// Whether one that an answer shows was not found, and may be there yet.
    pub fn lacks(pictures: &[J]) -> bool {
        pictures.iter().any(|one| matches!(one.str(WHY), Some(GONE | LATE)))
    }
}

/// What an answer is told to have of `targets`, the files it shows: those of
/// `before` that were there stay what they were.
pub fn told(targets: Vec<String>, before: &[J], from: Said) -> Told {
    let had = |(n, target): (usize, &String)| before.get(n).filter(|one| one.str(AS) == Some(target) && one.num("w").is_some());
    let known: Vec<Option<&J>> = targets.iter().enumerate().map(had).collect();
    let new: Vec<String> = targets.iter().zip(&known).filter(|(_, known)| known.is_none()).map(|(target, _)| target.clone()).collect();
    let mut found = if new.is_empty() { Vec::new() } else { look(new, from) }.into_iter();
    let mut all = Told::default();
    for (target, known) in targets.iter().zip(known) {
        let (picture, file) = match known {
            Some(known) => (known.clone(), J::Bool(true)),
            None => match found.next().unwrap_or(Found::Not(LATE)) {
                Found::Picture(path, seen, facts) => (said(facts, seen.len as usize).with("file", path.display().to_string()).with(AS, target.as_str()), seen.j()),
                Found::Not(why) => (J::obj().with(AS, target.as_str()).with(WHY, why), J::Null),
            },
        };
        all.pictures.push(picture);
        all.files.push(file);
    }
    all
}

#[cfg(test)]
mod tests;
