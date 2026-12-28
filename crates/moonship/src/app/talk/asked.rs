//! What an agent asks to run, as the card shows it: whole, each line in the
//! colours of a shell script, and what could look like something else by its
//! name. What a tool is given stands in the colours of that, and what is
//! neither in plain letters.

use super::text::{self, Ink, Pieces};
use crate::app::{files::syntax, glyphs::Style};
use crate::chat::js::J;

/// The most of it that is coloured, in bytes: a card is laid out each time it
/// is drawn, and one this long is a file.
const COLOURED: usize = 24 * 1024;

/// The rows of what the card `ask` shows, at most `width` points wide. Where
/// the breaks are only the screen's that showed it, no sign says that they
/// belong to the command.
pub(super) fn rows(ask: &J, width: f64) -> Vec<Pieces> {
    let code = ask.str("code").unwrap_or_default();
    let shown = text::as_is(code);
    let shown = if ask.flag("drawn") { shown.replace("␊\n", "\n") } else { shown };
    let of = match ask.str("title") {
        _ if code.len() > COLOURED => "",
        Some("Run this command?") => "a.sh",
        _ if code.starts_with(['{', '[']) => "a.json",
        _ if ask.str("what").is_some_and(|what| what.ends_with(".ipynb")) => "a.py",
        _ => "",
    };
    let of = syntax::language(of);
    shown.split('\n').flat_map(|line| text::wrap_pieces(toned(line, of).iter().map(|(words, ink)| (words.as_str(), *ink)), Ink::Label, Style::Diff, width, usize::MAX)).collect()
}

/// A line in its colours: what has a name in place of itself stands out
/// whatever it is in, and the sign at its end is quiet.
fn toned(line: &str, of: syntax::Language) -> Pieces {
    let lexed = syntax::lex(of, line);
    if lexed.iter().map(|(range, _)| range.len()).sum::<usize>() != line.len() {
        return text::named_pieces(line);
    }
    let mut pieces: Pieces = vec![];
    let mut push = |words: &str, ink: Ink| match pieces.last_mut() {
        Some((last, before)) if *before == ink => last.push_str(words),
        _ => pieces.push((words.to_owned(), ink)),
    };
    let mut at = 0;
    for (words, ink) in text::named_pieces(line) {
        let piece = at..at + words.len();
        at = piece.end;
        if ink != Ink::Label {
            push(&words, ink);
            continue;
        }
        for (range, tone) in &lexed {
            let (from, to) = (range.start.max(piece.start), range.end.min(piece.end));
            if from < to {
                push(&line[from..to], Ink::Tone(*tone));
            }
        }
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(code: &str) -> J {
        J::obj().with("title", "Run this command?").with("code", code)
    }

    fn read(row: &Pieces) -> String {
        row.iter().map(|(words, _)| words.as_str()).collect()
    }

    /// Every sign of it is there, whatever its colours, and a row is broken
    /// where it is full.
    #[test]
    fn a_command_has_its_colours_and_all_of_its_signs() {
        let rows = rows(&ask("rm -rf dist # \"old\"\n./build.sh --production"), 900.);
        assert_eq!(rows.iter().map(read).collect::<Vec<_>>(), ["rm -rf dist # \"old\"␊", "./build.sh --production"]);
        assert!(rows[0].iter().any(|(words, ink)| words.starts_with('#') && *ink == Ink::Tone(syntax::Tone::Comment)), "{:?}", rows[0]);
        assert_eq!(rows[0].last().unwrap(), &("␊".to_owned(), Ink::Tertiary));
        let long = format!("echo '{}'", "a b ".repeat(80));
        let rows = super::rows(&ask(&long), 300.);
        assert!(rows.len() > 3 && rows.iter().all(|row| text::wide(Style::Diff, &read(row)) <= 300.5));
        assert_eq!(rows.iter().map(read).collect::<String>().replace(' ', ""), long.replace(' ', ""));
    }

    /// What is named in place of itself stands out in a string and a comment
    /// as anywhere.
    #[test]
    fn what_hides_stands_out_in_any_colour() {
        for code in ["echo \"a\u{202e}b\"", "ls # a\u{202e}b", "rm a\u{202e}b"] {
            let rows = rows(&ask(code), 900.);
            assert!(rows[0].contains(&("‹U+202E›".to_owned(), Ink::Amber)), "{:?}", rows[0]);
        }
        // Read from a screen its breaks have no sign, and what is no command
        // has no colours.
        let drawn = J::obj().with("title", "Do you want to go on?").with("drawn", true).with("code", "if it is done\nthen go on");
        assert_eq!(rows(&drawn, 900.).iter().map(read).collect::<Vec<_>>(), ["if it is done", "then go on"]);
        assert!(rows(&drawn, 900.).iter().all(|row| row.len() == 1));
        let given = J::obj().with("title", "Allow lab › paint?").with("code", "{\n  \"colour\": \"red\"\n}");
        assert!(rows(&given, 900.)[1].len() > 1);
    }
}
