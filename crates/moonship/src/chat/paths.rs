//! The files an answer names (0.48): which of its words are the path of a
//! file that is there, for a client to make links of them, and since 0.51
//! also which are only the end of one, or its name alone (`seek`). It is
//! asked for the answers a client shows, and looked at off the program's
//! loop, on the computer the chat runs on: each place once for a request.

use super::asked::Later;
use super::js::J;
use super::pulls::{Pull, named};
use super::several::Place;
use std::path::Path;

mod looks;
mod names;
mod seek;
mod words;
mod worked;
use looks::Looks;
pub use looks::far;
pub use names::Kept;
use seek::{From, Seek};
pub use words::{begins_at, ends_at, named};
use words::{Said, said_in};
pub use worked::{Around, Did, STEPS, Step, Steps, Worked, into};

/// How many answers one request may ask for, how much of each is read, how
/// many of its words are looked for, and how many files are told of each.
pub const ANSWERS: usize = 40;
const MOST: usize = 64 << 10;
const WORDS: usize = 300;
const FILES: usize = 60;

/// An answer that is asked for, with the folder the chat worked in then,
/// what was done around it, and the repositories of the project.
pub struct Answer {
    pub id: String,
    pub text: String,
    pub folder: String,
    pub around: Around,
    pub repositories: Box<dyn Fn() -> Vec<Place> + Send>,
    /// The pull requests of the conversation, each with whether the answer's
    /// own turn opened it.
    pub pulls: Vec<(Pull, bool)>,
}

/// Looks, for the request with `key`, which files the answers it asks for
/// name: `answer` is one of the chat by its id. The steps that are not in
/// memory are read from its `journal`, and the names of the project's files
/// are `kept` for the next.
pub fn ask(later: &mut Later, key: &str, request: &J, journal: Option<std::fs::File>, kept: &Kept, answer: impl FnMut(&str) -> Option<Answer>) {
    let answers: Vec<Answer> = request.arr("of").iter().filter_map(J::as_str).filter_map(answer).take(ANSWERS).collect();
    let kept = kept.clone();
    later.job("paths", key, false, move || Ok(told(&answers, Steps::new(journal), &kept)));
}

/// The files that each of `answers` names, by the answer's id: the `words` as
/// they stand there, the whole `path` or the `several` they may be of, and
/// the `line` where one is named. A path that begins nowhere begins at the
/// answer's folder.
fn told(answers: &[Answer], mut steps: Steps, kept: &Kept) -> J {
    let mut looks = Looks::new("");
    let home = looks.home.clone();
    let all: Vec<(Vec<Said>, Worked)> = answers
        .iter()
        .map(|answer| {
            looks.begin_at(&answer.folder);
            let end = (0..=answer.text.len().min(MOST)).rev().find(|&end| answer.text.is_char_boundary(end)).unwrap_or(0);
            let said = said_in(&answer.text[..end], &mut looks, WORDS);
            let worked = if said.is_empty() { Worked::default() } else { Worked::of(&answer.around, &mut steps, &answer.folder, home.as_deref()) };
            (said, worked)
        })
        .collect();
    // The journal is let go of before the project is gone through.
    drop(steps);
    let wanted = all.iter().flat_map(|(said, _)| said).filter(|said| said.there.is_none()).map(Said::name).collect();
    let mut seek = Seek::new(looks, kept, wanted);
    let mut files = |answer: &Answer, (said, worked): (Vec<Said>, Worked)| {
        seek.looks.begin_at(&answer.folder);
        let from = From { folder: Path::new(&answer.folder), worked: &worked, repositories: &answer.repositories };
        J::Arr(said.iter().filter_map(|said| file(said, &mut seek, &from)).take(FILES).collect())
    };
    let told = answers.iter().zip(all).map(|(answer, all)| (answer.id.clone(), files(answer, all))).collect();
    let told = J::obj().with("paths", J::Obj(told)).with("names", true);
    let pulls: Vec<(String, J)> = answers.iter().map(|answer| (answer.id.clone(), J::Arr(named::told(&answer.text, &answer.folder, &answer.pulls)))).filter(|(_, named)| !named.as_arr().is_empty()).collect();
    if pulls.is_empty() { told } else { told.with("pulls", J::Obj(pulls)) }
}

/// What `said` is told as: nothing where no file is called so.
fn file(said: &Said, seek: &mut Seek, from: &From) -> Option<J> {
    let found = seek.find(said, from);
    let whole = |path: &Path| path.to_string_lossy().into_owned();
    let mut file = J::obj().with("words", said.words);
    match &found.paths[..] {
        [] => return None,
        [one] => file.set("path", whole(one)),
        several => {
            if let Some(there) = &said.there {
                file.set("path", whole(there));
            }
            file.set("several", J::Arr(several.iter().map(|path| J::from(whole(path))).collect()));
            if found.more > 0 {
                file.set("more", found.more as u64);
            }
        }
    }
    if let Some(line) = said.line {
        file.set("line", line as u64);
    }
    Some(file)
}

#[cfg(test)]
mod tests;
