//! The words in the box under a step, chosen and copied by the letter as those
//! of an answer are: of the command that ran and of what came of it. What the
//! box says itself, as how many lines it leaves out, is a button there and
//! none of them; the sign of the shell and what sets a line in are drawn
//! alone.

use super::super::text::{Laid, Line, Run, wide};
use super::*;

/// How far the words are from the left edge of the box.
pub const LEFT: f64 = 13.;

/// What was printed is counted from here on, behind any command.
const CAME: usize = usize::MAX / 2;

/// The lines of a box as text, each where it is drawn. Of what was printed
/// `cut` bytes are not here, which were before it.
pub(super) fn words_of(lines: &[BoxLine], tops: &Tops, cut: usize) -> Laid {
    let mut laid = Laid::default();
    let mut before: Option<(i8, usize)> = None;
    for (k, line) in lines.iter().enumerate().filter(|(_, line)| matches!(line.sign, 0 | RAN)) {
        let set_in = line.set_in.min(line.text.len());
        let (own, x) = (line.own(), wide(Style::Printed, &line.text[..set_in]));
        let text = line.text[set_in..].to_owned();
        let src = if line.sign == RAN { own.start } else { CAME.saturating_add(cut).saturating_add(own.start) };
        // One that is empty has no letters, and is a line all the same.
        let run = Run { x: 0., width: wide(Style::Printed, &text), text, style: Style::Printed, ink: Ink::Secondary, code: false, strike: false, looks: 0, link: None, src, drawn: None };
        let goes_on = goes_on(line, before).then_some(0);
        before = Some((line.sign, own.end));
        laid.widest = laid.widest.max(x + run.width);
        laid.lines.push(Line { x, y: tops.line(k), height: printed::row(), runs: vec![run], goes_on, ..Line::default() });
    }
    laid.height = laid.lines.last().map_or(0., |line| line.y + line.height);
    laid
}

/// What is chosen of a box, from a letter of a line to one of another: a line
/// the box broke is one again. All of it goes with the signs it has there and
/// with what it says of what it leaves out.
pub fn chosen(row: &Row, from: Option<(usize, usize)>, to: Option<(usize, usize)>) -> Option<String> {
    let Body::Box { lines, more, out, laid } = &row.body else { return None };
    let mut all: Vec<String> = vec![];
    let mut add = |words: &str, goes_on: bool| match all.last_mut().filter(|_| goes_on) {
        Some(last) => last.push_str(words),
        None => all.push(words.to_owned()),
    };
    if from.or(to).is_some() {
        let ((first, start), (last, end)) = (from.unwrap_or_default(), to.unwrap_or((usize::MAX, usize::MAX)));
        for (n, line) in laid.lines.iter().enumerate().filter(|(n, _)| (first..=last).contains(n)) {
            let start = if n == first { start } else { 0 };
            let end = if n == last { end } else { usize::MAX };
            add(&line_text(line).chars().skip(start).take(end.saturating_sub(start)).collect::<String>(), line.goes_on.is_some());
        }
        return Some(all.join("\n"));
    }
    let over = *out == Some(Side::End);
    let ran = lines.iter().take_while(|line| matches!(line.sign, RAN | CUT)).count();
    let mut before = None;
    for (k, line) in lines.iter().enumerate() {
        if let Some(more) = more.as_ref().filter(|_| over && k == ran) {
            add(more, false);
        }
        let goes_on = goes_on(line, before);
        add(if goes_on { &line.text[line.set_in.min(line.text.len())..] } else { &line.text }, goes_on);
        before = Some((line.sign, line.own().end));
    }
    if let Some(more) = more.as_ref().filter(|_| out.is_some() && (!over || lines.len() == ran)) {
        add(more, false);
    }
    Some(all.join("\n"))
}

/// Whether a line of a box is the rest of the one `before` it, which had that
/// sign and ended there: the box was too narrow for all of it.
fn goes_on(line: &BoxLine, before: Option<(i8, usize)>) -> bool {
    matches!(line.sign, 0 | RAN) && line.at > 0 && before == Some((line.sign, line.at))
}

/// The line and the letter of `now` that were those `place` of `was`, the
/// box as it stood before: none where they are out of sight.
pub fn carried(was: &Laid, now: &Laid, (line, char): (usize, usize)) -> Option<(usize, usize)> {
    let stands = |laid: &Laid| laid.lines.get(line).and_then(|line| line.runs.first()).map(|run| (run.src, run.text.clone()));
    // The same line, built anew.
    if stands(was) == stands(now) {
        return Some((line, char));
    }
    let run = was.lines.get(line)?.runs.first()?;
    let at = run.src + run.text.chars().take(char).map(char::len_utf8).sum::<usize>();
    let own = |line: &Line| line.runs.first().map(|run| run.src..=run.src + run.text.len()).filter(|own| own.contains(&at));
    // Where one line ends and goes on in the next, at the end of the first.
    let (n, from) = now.lines.iter().enumerate().find_map(|(n, line)| Some((n, *own(line)?.start())))?;
    let text = &now.lines[n].runs[0].text;
    Some((n, text.char_indices().take_while(|(k, _)| from + k < at).count()))
}

#[cfg(test)]
mod tests {
    use super::super::tests::conversation;
    use super::*;
    use crate::chat::js::J;

    /// The box under a command that was opened, `how` else.
    fn row_of_box(ran: &str, printed: &str, width: f64, how: impl Fn(&mut Opened)) -> Row {
        let mut opened = Opened { steps: ["s".to_owned()].into(), ..Opened::default() };
        how(&mut opened);
        let step = J::obj().with("id", "s").with("kind", "step").with("verb", "run").with("title", "Ran").with("what", ran).with("state", "done").with("out", printed);
        let set = J::obj().with("n", 1.).with("set", J::Arr(vec![step])).text();
        build(&conversation(&[&set]), &mut Cache::default(), &opened, width, 0.).rows.into_iter().find(|row| row.part == 1).expect("a box")
    }

    const RAN_LONG: &str = "curl -sSL --max-time 8 'https://example.com/api/models/orbit/notes/tree/main'\necho\ncat notes.md | head -c 1800";

    #[test]
    fn a_command_and_what_it_printed_are_chosen_by_the_letter() {
        let row = row_of_box(RAN_LONG, "one\n\nthree çığ\n", 700., |_| {});
        let Body::Box { laid, .. } = &row.body else { panic!("{row:?}") };
        let read: Vec<(String, bool)> = laid.lines.iter().map(|line| (line_text(line), line.goes_on.is_some())).collect();
        let words = |line: &str| (line.to_owned(), false);
        assert_eq!(read, [words(&RAN_LONG[..RAN_LONG.find('\n').unwrap()]), words("echo"), words("cat notes.md | head -c 1800"), words("one"), words(""), words("three çığ")]);
        // Behind the sign of the shell, and as high as what is drawn.
        assert!(laid.lines[0].x > 10. && laid.lines[3].x == 0. && laid.lines[3].y > laid.lines[2].y + laid.lines[2].height, "{laid:?}");
        assert_eq!(chosen(&row, Some((0, 5)), Some((0, 9))).unwrap(), "-sSL");
        assert_eq!(chosen(&row, Some((1, 0)), Some((3, 3))).unwrap(), "echo\ncat notes.md | head -c 1800\none");
        assert_eq!(chosen(&row, Some((3, 1)), None).unwrap(), "ne\n\nthree çığ");
        assert_eq!(chosen(&row, Some((4, 0)), Some((5, 5))).unwrap(), "\nthree");
        assert_eq!(chosen(&row, None, Some((0, 4))).unwrap(), "curl");
    }

    #[test]
    fn a_line_the_box_broke_is_copied_as_one() {
        let long = format!("{}end", "word ".repeat(60));
        let row = row_of_box(&format!("echo {long}"), &format!("{long}\nlast"), 420., |opened| {
            opened.whole.insert("s".into());
        });
        let Body::Box { laid, .. } = &row.body else { panic!("{row:?}") };
        let broken = laid.lines.iter().filter(|line| line.goes_on.is_some()).count();
        assert!(broken > 6, "{laid:?}");
        let last = laid.lines.len() - 1;
        assert_eq!(chosen(&row, Some((0, 0)), Some((last, 4))).unwrap(), format!("echo {long}\n{long}\nlast"));
        // All of it has the signs, and is broken no more either.
        assert_eq!(chosen(&row, None, None).unwrap().lines().filter(|line| !line.starts_with("Show")).collect::<Vec<_>>(), [format!("$ echo {long}"), long.clone(), "last".into()]);
    }

    #[test]
    fn what_is_left_out_is_no_text_to_choose_but_is_said_of_all_of_it() {
        let ran = (1..=9).map(|n| format!("echo {n}")).collect::<Vec<_>>().join("\n");
        let printed = (1..=30).map(|n| format!("row {n}")).collect::<Vec<_>>().join("\n");
        let row = row_of_box(&ran, &printed, 700., |_| {});
        let Body::Box { laid, .. } = &row.body else { panic!("{row:?}") };
        assert!(laid.lines.iter().all(|line| !line_text(line).contains("lines")), "{laid:?}");
        let all = chosen(&row, None, None).unwrap();
        assert!(all.starts_with("$ echo 1\n  echo 2\n  echo 3\n  echo 4\n5 more lines\n18 earlier lines\nrow 19\n") && all.ends_with("\nrow 30"), "{all}");
    }

    #[test]
    fn what_is_chosen_stays_on_its_letters_as_more_of_it_shows() {
        let printed = (1..=30).map(|n| format!("row {n}")).collect::<Vec<_>>().join("\n");
        let was = row_of_box("sh all.sh", &printed, 700., |_| {});
        let now = row_of_box("sh all.sh", &printed, 700., |opened| {
            opened.out.insert("s".into(), 40);
        });
        let (Body::Box { laid: was, .. }, Body::Box { laid: now, .. }) = (&was.body, &now.body) else { panic!() };
        let line = |laid: &Laid, words: &str| laid.lines.iter().position(|line| line_text(line) == words).unwrap();
        assert!(line(was, "row 22") < line(now, "row 22"));
        assert_eq!(carried(was, now, (line(was, "row 22"), 4)), Some((line(now, "row 22"), 4)));
        assert_eq!(carried(now, was, (line(now, "row 22"), 6)), Some((line(was, "row 22"), 6)));
        // Built anew as it was, it stands just as it did: also at the start of
        // a line, and in one of which nothing can be chosen yet.
        let again = row_of_box("sh all.sh", &printed, 700., |_| {});
        let Body::Box { laid: again, .. } = &again.body else { panic!() };
        assert!((0..was.lines.len()).all(|n| carried(was, again, (n, 0)) == Some((n, 0))));
        assert_eq!(carried(&Laid::default(), &Laid::default(), (0, 0)), Some((0, 0)));
        assert_eq!(carried(&Laid::default(), now, (0, 0)), None);
        // Out of sight there is nothing it could stay on.
        assert_eq!(carried(now, was, (line(now, "row 3"), 0)), None);
    }
}
