//! What a person gives beside the choices of a question (0.51): notes, and
//! files. An agent takes nothing but words with an answer, so the files stand
//! behind those, each on a line that says where it lies. What its own record
//! has of an answer is taken apart again the same way, so that the card shows
//! what was written, and the files as files.

use super::js::J;
use super::pictures;
use std::path::Path;

/// The most files that go with one question.
pub const MOST: usize = 10;

const PICTURE: &str = "Attached image: ";
const FILE: &str = "Attached file: ";

/// What the agent reads beside the choices of `question`: the notes, then the
/// files, a line each. None where there is neither.
pub fn told(answer: &J, question: &str) -> Option<String> {
    let of = |what: &str| answer.get(what).and_then(|all| all.get(question));
    let words = of("notes").and_then(J::as_str).map(str::trim).filter(|words| !words.is_empty());
    let line = |file: &J| {
        let what = if file.str("type").is_some_and(|kind| kind.starts_with("image/")) { PICTURE } else { FILE };
        // In quotes, so that the end of a path with blanks is plain.
        format!("{what}{}", J::from(file.str("path").unwrap_or_default()).text())
    };
    let files: Vec<String> = of("files").map(J::as_arr).unwrap_or_default().iter().map(line).collect();
    let files = Some(files.join("\n")).filter(|files| !files.is_empty());
    let all: Vec<&str> = words.into_iter().chain(files.as_deref()).collect();
    (!all.is_empty()).then(|| all.join("\n\n"))
}

/// What the agent read beside a choice, taken apart: the notes as they were
/// written, and the files.
pub fn apart(read: &str) -> (&str, Vec<J>) {
    let (mut words, mut files) = (read.trim_end(), Vec::new());
    loop {
        let (before, last) = words.rsplit_once('\n').unwrap_or(("", words));
        let Some(file) = file(last) else { break };
        files.insert(0, file);
        words = before;
    }
    // An empty line stands between the two: without one, or with words alone,
    // the lines are the person's own.
    if !files.is_empty() && !words.is_empty() && !words.ends_with('\n') {
        return (read.trim_end(), Vec::new());
    }
    (words.trim_end(), files)
}

fn file(line: &str) -> Option<J> {
    let (path, picture) = line.strip_prefix(PICTURE).map(|path| (path, true)).or_else(|| line.strip_prefix(FILE).map(|path| (path, false)))?;
    let path = J::parse(path)?;
    let path = path.as_str().filter(|path| path.starts_with('/'))?;
    let name = Path::new(path).file_name()?.to_string_lossy().into_owned();
    let mut file = J::obj().with("name", name).with("path", path);
    // A picture that is still there can be shown, as one of a message.
    if let Some(facts) = Some(Path::new(path)).filter(|_| picture).and_then(pictures::of_file) {
        file.set("type", facts.kind);
        file.set("w", u64::from(facts.width));
        file.set("h", u64::from(facts.height));
    }
    Some(file)
}

/// All the files of an answer, in the order its card has the questions in.
pub fn files<'a>(card: &'a J) -> Vec<&'a J> {
    let given = card.get("answer").and_then(|answer| answer.get("files"));
    card.arr("questions").iter().filter_map(|question| given?.get(question.str("id")?)).flat_map(J::as_arr).collect()
}

#[cfg(test)]
mod tests {
    use super::{apart, files, told};
    use crate::chat::js::J;

    fn answer(text: &str) -> J {
        J::parse(text).unwrap()
    }

    #[test]
    fn files_stand_behind_the_notes_a_line_each_and_come_apart_again() {
        let given = answer(
            r#"{"by":"Ada","answers":{"q1":["a"]},"notes":{"q1":" a deep one\nas on the sketch ","q2":"  "},"files":{"q1":[{"name":"my sketch.png","path":"/up/1/my sketch.png","type":"image/png"},{"name":"say \"hi\".log","path":"/up/2/say \"hi\".log","type":"text/plain"}],"q3":[{"name":"a.txt","path":"/up/a.txt"}]}}"#,
        );
        let first = told(&given, "q1").unwrap();
        assert_eq!(first, "a deep one\nas on the sketch\n\nAttached image: \"/up/1/my sketch.png\"\nAttached file: \"/up/2/say \\\"hi\\\".log\"");
        // Nothing but blanks is nothing, and files alone are something.
        assert_eq!(told(&given, "q2"), None);
        assert_eq!(told(&given, "q3").as_deref(), Some("Attached file: \"/up/a.txt\""));
        assert_eq!(told(&given, "q4"), None);

        let (words, found) = apart(&first);
        assert_eq!(words, "a deep one\nas on the sketch");
        assert_eq!(J::Arr(found).text(), r#"[{"name":"my sketch.png","path":"/up/1/my sketch.png"},{"name":"say \"hi\".log","path":"/up/2/say \"hi\".log"}]"#);
        let (words, found) = apart("Attached file: \"/up/a.txt\"");
        assert_eq!((words, found.len()), ("", 1));
    }

    #[test]
    fn words_of_ones_own_that_only_look_like_a_file_stay_words() {
        for own in ["a deep one", "See this.\nAttached file: \"/up/a.txt\"", "Attached file: a.txt", "Attached file: \"a.txt\"", "Attached image: \"/up/a.png\" is the old one"] {
            assert_eq!(apart(own), (own, Vec::new()), "{own}");
        }
    }

    #[test]
    fn the_files_of_an_answer_are_counted_in_the_order_of_its_questions() {
        let card = answer(r#"{"questions":[{"id":"q1"},{"id":"q2"},{"id":"q3"}],"answer":{"files":{"q3":[{"name":"c"}],"q1":[{"name":"a"},{"name":"b"}]}}}"#);
        let names: Vec<&str> = files(&card).into_iter().filter_map(|file| file.str("name")).collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert!(files(&answer(r#"{"questions":[{"id":"q1"}],"answer":{"answers":{"q1":["a"]}}}"#)).is_empty());
        assert!(files(&answer(r#"{"questions":[{"id":"q1"}]}"#)).is_empty());
    }
}
