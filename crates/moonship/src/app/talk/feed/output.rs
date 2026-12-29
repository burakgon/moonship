//! What stands under the step of a command, or of what was read or found,
//! once that is opened: the command, where the step's line has no room for
//! all of it, and what it printed. Of a long output that is its end; of one
//! whose command failed the lines before that which say why, too.

use super::super::{cause, command, printed};
use super::*;

/// How many rows of a command stand there at first.
const RAN_FIT: usize = 4;

/// How many rows of the end of an output stand under those that say why its
/// command failed.
const LAST: usize = 5;

/// What the line says from which the path of an agent's own file with the
/// whole output is copied.
pub const LOG: &str = "Not all of it is here · Copy Log Path";

/// What a step printed, as its box shows it.
pub fn said(item: &Item) -> &str {
    crate::chat::printed::said(&item.j)
}

/// A row of what a step printed: the line it is of, its letters in their
/// looks, and where they begin in all of it, behind so many that set it in.
pub struct PrintedRow {
    of: usize,
    look: printed::Row,
    at: usize,
    set_in: usize,
}

impl PrintedRow {
    pub fn line(&self) -> BoxLine {
        BoxLine { text: printed::words(&self.look), look: self.look.clone(), at: self.at, set_in: self.set_in, ..BoxLine::default() }
    }

    /// Where the next begins, of the same line.
    pub fn end(&self) -> usize {
        self.at + self.look.iter().map(|(words, _)| words.len()).sum::<usize>().saturating_sub(self.set_in)
    }
}

/// What a step printed in rows at most `width` points wide: a line longer than
/// that goes on in the next, two letters in.
pub fn rows_of(out: &str, width: f64) -> Vec<PrintedRow> {
    let (mut rows, mut from) = (vec![], 0);
    for (of, line) in printed::lines(out).iter().enumerate() {
        for (k, look) in printed::wrap(line, width, usize::MAX).into_iter().enumerate() {
            let row = PrintedRow { of, look, at: from, set_in: if k > 0 { 2 } else { 0 } };
            from = row.end();
            rows.push(row);
        }
        from += 1;
    }
    rows
}

/// A command as its rows have it.
pub fn as_run(command: &str) -> String {
    let line = |line: &str| text::as_is(&line.trim_end_matches('\r').replace('\t', "    "));
    command.trim_end().split('\n').map(line).collect::<Vec<_>>().join("\n")
}

/// The rows of a command, each with where its letters begin in that, behind
/// the sign of a shell.
fn ran_rows(command: &str, width: f64) -> Vec<BoxLine> {
    let (whole, mut from, mut lines) = (as_run(command), 0, vec![]);
    for inks in command::rows(command, width) {
        let text: String = inks.iter().map(|(words, _)| words.as_str()).collect();
        let row = BoxLine { text, inks, sign: RAN, at: from, set_in: 2, ..BoxLine::default() };
        // The next is of the same line, or behind its end.
        from = row.own().end;
        from += usize::from(whole[from.min(whole.len())..].starts_with('\n'));
        lines.push(row);
    }
    lines
}

/// Whether the chat's program left out some of what a step printed, and has
/// it still.
pub fn lacks(item: &Item) -> bool {
    lacks_printed(item) || super::super::given::lacks(item)
}

fn lacks_printed(item: &Item) -> bool {
    item.j.num("cut").is_some_and(|cut| cut > 0.) && item.str("out").len() <= SENT && !item.whole
}

/// Whether a command is known to have printed nothing.
pub(super) fn silent(item: &Item) -> bool {
    item.str("verb") == "run" && matches!(item.str("state"), "done" | "failed") && item.j.get("out").is_some() && said(item).trim().is_empty()
}

/// Where the lines of a box are under its top, in points.
pub struct Tops {
    /// So many lines are of the command, and how far the others are from those.
    pub ran: usize,
    pub gap: f64,
    /// The line that says what is left out, where there is one.
    pub more: f64,
    over: bool,
}

impl Tops {
    pub fn of(lines: &[BoxLine], more: bool, side: Option<Side>) -> Tops {
        let ran = lines.iter().take_while(|line| matches!(line.sign, RAN | CUT)).count();
        let gap = if ran > 0 && (more || lines.len() > ran) { RAN_GAP } else { 0. };
        let first = side == Some(Side::Beginning);
        Tops { ran, gap, more: 10. + printed::row() * if first { lines.len() } else { ran } as f64 + gap, over: more && !first }
    }

    /// Where line `k` is.
    pub fn line(&self, k: usize) -> f64 {
        let row = printed::row();
        10. + row * k as f64 + if k >= self.ran { self.gap + if self.over { row } else { 0. } } else { 0. }
    }
}

/// What a press at height `y` of the box under a step does: the rest of the
/// command shows, or more of what it printed; or the path is copied of the
/// file its agent keeps all of that in.
pub fn in_box(row: &Row, y: f64) -> Option<Act> {
    let Body::Box { lines, more, out, .. } = &row.body else { return None };
    let tops = Tops::of(lines, more.is_some(), *out);
    let on = |top: f64| (top..top + printed::row()).contains(&y);
    if more.is_some() && on(tops.more) {
        return row.act.clone();
    }
    let id = || row.id.clone();
    match lines.iter().enumerate().find(|(k, _)| on(tops.line(*k)))?.1.sign {
        CUT => Some(Act::Whole(id())),
        BETWEEN => Some(Act::Out(id())),
        CUT_SHORT => Some(Act::CopyLog(id())),
        _ => None,
    }
}

fn note(text: String, sign: i8) -> BoxLine {
    BoxLine { text, sign, ..BoxLine::default() }
}

/// "1 earlier line", "14 earlier lines".
fn lines_of(n: usize, which: &str) -> String {
    format!("{n} {which} line{}", if n == 1 { "" } else { "s" })
}

/// The box under a step as it was made last.
#[derive(Debug, Clone)]
struct Made {
    lines: Rc<[BoxLine]>,
    more: Option<String>,
    side: Option<Side>,
    /// Whether a press on what it says is left out brings that.
    brings: bool,
    /// Its words, to be chosen.
    laid: Rc<Laid>,
}

/// What it was made of: the change its item had, how wide and large its words
/// are, and how much of them was asked for.
#[derive(Debug, PartialEq)]
struct Of {
    rev: u64,
    width: i64,
    size: Size,
    fit: usize,
    /// Whether its command stands in it, and all of that; and what it printed.
    ran: bool,
    whole: bool,
    prints: bool,
}

/// A box, kept until its step changes or the column does.
#[derive(Debug)]
pub(super) struct Kept(Of, Made);

/// Rows of what a step printed, as they stand in a box.
fn shown(rows: &[PrintedRow]) -> Vec<BoxLine> {
    rows.iter().map(PrintedRow::line).collect()
}

/// The box of `item`, its words `width` points wide: `ran` is its command,
/// where that stands in it, `whole` where all of it does; what it printed is
/// in `fit` rows, where it does.
fn made(item: &Item, width: f64, ran: Option<&str>, whole: bool, fit: usize, prints: bool) -> Made {
    let mut lines = vec![];
    if let Some(ran) = ran {
        let mut rows = ran_rows(ran, width);
        let more = rows.len().saturating_sub(RAN_FIT);
        if more > 1 && !whole {
            rows.truncate(RAN_FIT);
        }
        lines.extend(rows);
        if more > 1 {
            lines.push(note(if whole { "Show Less".into() } else { lines_of(more, "more") }, CUT));
        }
    }
    let (mut more, mut brings, mut side) = (None, false, None);
    if prints {
        let dropped = item.j.num("cut").unwrap_or(0.) as u64;
        // What the program left out comes with a press, too; beyond what it
        // keeps there is no more.
        let asks = lacks(item);
        let run = item.str("verb") == "run";
        let (all, left) = in_rows(item, width, fit, run);
        side = Some(if run { Side::End } else { Side::Beginning });
        more = match left {
            0 if dropped == 0 || !run => None,
            n if n == 0 || run && asks => Some(format!("{} earlier", crate::app::attached::bytes(dropped))),
            n => Some(lines_of(n, if run { "earlier" } else { "more" })),
        };
        brings = left > 0 || asks || all.iter().any(|line| line.sign == BETWEEN);
        lines.extend(all);
        if !item.str("log").is_empty() {
            lines.push(note(LOG.into(), CUT_SHORT));
        }
    } else if silent(item) {
        lines.push(note("No output.".into(), NOTHING));
    }
    let laid = in_box::words_of(&lines, &Tops::of(&lines, more.is_some(), side), item.j.num("cut").unwrap_or(0.) as usize);
    Made { lines: lines.into(), more, side, brings, laid: Rc::new(laid) }
}

/// The rows of what a step printed that are in sight, and how many of its
/// lines are left out before them, or behind those of what was read.
fn in_rows(item: &Item, width: f64, fit: usize, run: bool) -> (Vec<BoxLine>, usize) {
    let rows = rows_of(said(item), width);
    // The line that says of one that is left out is as high as that.
    let skipped = Some(rows.len().saturating_sub(fit)).filter(|n| *n > 1).unwrap_or(0);
    if skipped == 0 {
        return (shown(&rows), 0);
    }
    if !run {
        return (shown(&rows[..rows.len() - skipped]), rows[rows.len() - 1].of + 1 - rows[rows.len() - skipped].of);
    }
    let plain = |skipped: usize| (shown(&rows[skipped..]), rows[skipped - 1].of + 1);
    if !mended::bad(&item.j) {
        return plain(skipped);
    }
    // Why it failed stands in sight, over its end.
    let words: Vec<String> = printed::lines(said(item)).iter().map(printed::words).collect();
    let Some(why) = cause::of(&words) else { return plain(skipped) };
    let at = |line: usize| rows.partition_point(|row| row.of < line);
    let (from, to) = (at(why.start), at(why.end).min(at(why.start) + FIT));
    if from >= skipped {
        return plain(skipped);
    }
    let from = if from == 1 { 0 } else { from };
    let last = if fit > FIT { skipped } else { rows.len() - LAST };
    if to + 1 >= last {
        return (shown(&rows[from..]), rows[from].of);
    }
    let mut seen = shown(&rows[from..to]);
    seen.push(note(lines_of(rows[last - 1].of + 1 - rows[to].of, "more"), BETWEEN));
    seen.extend(shown(&rows[last..]));
    (seen, rows[from].of)
}

impl<'a> Builder<'a> {
    /// The box under a step: `ran` is its command, where that is not all in
    /// its line; `prints` where what it printed stands there, too.
    pub(super) fn output(&mut self, item: &'a Item, indent: f64, ran: Option<&str>, prints: bool) {
        let room = self.width - indent - 25.;
        let (width, whole) = (room - 26., self.opened.whole.contains(&item.id));
        let fit = self.opened.out.get(&item.id).copied().unwrap_or(FIT);
        let of = Of { rev: item.rev, width: (width * 4.).round() as i64, size: Size::now(), fit, ran: ran.is_some(), whole, prints };
        let Made { lines, more, side, brings, laid } = self.kept(item, 1, of, || made(item, width, ran, whole, fit, prints));
        let height = 20. + Tops::of(&lines, more.is_some(), side).gap + printed::row() * (lines.len() + usize::from(more.is_some())) as f64;
        self.y += 5.;
        self.push(item, 1, Kind::Box, height, indent + 25., room, Body::Box { lines, more, out: side, laid }, brings.then(|| Act::Out(item.id.clone())));
        self.y += 7.;
    }

    /// The last lines a command that runs has printed so far.
    pub(super) fn last_printed(&mut self, item: &'a Item, width: f64) -> Rc<[BoxLine]> {
        let of = Of { rev: item.rev, width: (width * 4.).round() as i64, size: Size::now(), fit: LIVE, ran: false, whole: false, prints: true };
        let last = || {
            let rows = rows_of(item.str("out"), width);
            Made { lines: shown(&rows[rows.len().saturating_sub(LIVE)..]).into(), more: None, side: None, brings: false, laid: Rc::default() }
        };
        self.kept(item, 8, of, last).lines
    }

    /// The box a step had at the last build, or as it is made now where
    /// anything of it is another.
    fn kept(&mut self, item: &Item, part: u8, of: Of, make: impl FnOnce() -> Made) -> Made {
        let key = (item.id.clone(), part);
        self.used.insert(key.clone());
        if let Some(Kept(was, made)) = self.cache.boxes.get(&key)
            && *was == of
        {
            return made.clone();
        }
        let made = make();
        self.cache.boxes.insert(key, Kept(of, made.clone()));
        made
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::conversation;
    use super::*;
    use crate::chat::js::J;

    /// The box under a command that was opened, and its lines: each sign with
    /// its words.
    fn opened(step: J, how: impl Fn(&mut Opened)) -> Option<(Row, Vec<(i8, String)>)> {
        let mut opened = Opened { steps: ["s".to_owned()].into(), ..Opened::default() };
        how(&mut opened);
        let set = J::obj().with("n", 1.).with("set", J::Arr(vec![step.with("id", "s").with("kind", "step").with("verb", "run").with("title", "Ran")])).text();
        let row = build(&conversation(&[&set]), &mut Cache::default(), &opened, 700., 0.).rows.into_iter().find(|row| row.part == 1)?;
        let Body::Box { lines, .. } = &row.body else { panic!("{row:?}") };
        let lines = lines.iter().map(|line| (line.sign, line.text.clone())).collect();
        Some((row, lines))
    }

    fn step(what: &str, state: &str, out: &str) -> J {
        J::obj().with("what", what).with("state", state).with("out", out)
    }

    fn numbered(from: usize, to: usize) -> String {
        (from..=to).map(|n| format!("test {n} ... ok\n")).collect()
    }

    #[test]
    fn why_a_command_failed_stands_in_sight_over_its_end() {
        let out = numbered(1, 14) + "thread 'finds' panicked at src/search.rs:41:9:\nassertion failed: city == 2\nnote: run with `RUST_BACKTRACE=1` environment variable\n" + &numbered(15, 40) + "test result: FAILED. 40 passed; 1 failed\n";
        let (row, lines) = opened(step("cargo test", "failed", &out).with("exit", 101.), |_| {}).unwrap();
        let line = |sign: i8, text: &str| (sign, text.to_owned());
        assert_eq!(lines, [line(0, "thread 'finds' panicked at src/search.rs:41:9:"), line(0, "assertion failed: city == 2"), line(BETWEEN, "23 more lines"), line(0, "test 37 ... ok"), line(0, "test 38 ... ok"), line(0, "test 39 ... ok"), line(0, "test 40 ... ok"), line(0, "test result: FAILED. 40 passed; 1 failed")]);
        let Body::Box { more, .. } = &row.body else { panic!() };
        assert_eq!((more.as_deref(), row.height), (Some("14 earlier lines"), 20. + 9. * 18.));
        // Either line brings what it says is left out.
        let press = |k: usize| in_box(&row, 10. + 18. * k as f64 + 9.);
        assert_eq!((press(0), press(3), press(1), press(8)), (Some(Act::Out("s".into())), Some(Act::Out("s".into())), None, None));
        let (_, lines) = opened(step("cargo test", "failed", &out).with("exit", 101.), |opened| _ = opened.out.insert("s".into(), FIT + FIT_MORE)).unwrap();
        assert_eq!((lines.len(), &lines[0].1), (44, &"test 1 ... ok".to_owned()));
        // One that went well shows its end, whatever is told there, and one
        // that failed where its end says why.
        let (_, lines) = opened(step("cargo test", "done", &out).with("exit", 0.), |_| {}).unwrap();
        assert_eq!((lines.len(), &lines[0].1), (FIT, &"test 30 ... ok".to_owned()));
        let (_, lines) = opened(step("make", "failed", &(numbered(1, 30) + "fatal: no such remote\n")).with("exit", 1.), |_| {}).unwrap();
        assert_eq!((lines.len(), &lines[0].1, &lines[11].1), (FIT, &"test 20 ... ok".to_owned(), &"fatal: no such remote".to_owned()));
        // Nothing is left out for one line alone.
        let (row, lines) = opened(step("make", "done", &numbered(1, 13)), |_| {}).unwrap();
        assert!(lines.len() == 13 && matches!(&row.body, Body::Box { more: None, .. }));
    }

    /// The end of an output is told by itself. Once all there is of it came,
    /// what lies before that is only said, and nothing is asked for again.
    #[test]
    fn what_no_program_has_any_more_is_not_offered() {
        let told = step("make", "done", "the end\n").with("exit", 0.).with("cut", 90_000.).with("id", "s").with("kind", "step").with("verb", "run").with("title", "Ran");
        let mut conv = conversation(&[&J::obj().with("n", 1.).with("set", J::Arr(vec![told.clone()])).text()]);
        let opened = Opened { steps: ["s".to_owned()].into(), ..Opened::default() };
        let more = |conv: &Conversation| build(conv, &mut Cache::default(), &opened, 700., 0.).rows.into_iter().find_map(|row| if let Body::Box { more, .. } = row.body { Some((more, row.act)) } else { None }).unwrap();
        let earlier = Some(format!("{} earlier", crate::app::attached::bytes(90_000)));
        assert_eq!(more(&conv), (earlier.clone(), Some(Act::Out("s".into()))));
        conv.whole(&J::obj().with("item", told.clone()));
        assert!(!lacks(conv.get("s").unwrap()));
        assert_eq!(more(&conv), (earlier, None));
        // Told anew by itself it is asked for once more.
        conv.apply(&J::obj().with("n", 2.).with("set", J::Arr(vec![told])));
        assert!(lacks(conv.get("s").unwrap()));
    }

    /// The rows of an output are made once, however often the conversation is
    /// laid out: anew only as it grows, or as more of it is asked for.
    #[test]
    fn the_rows_of_an_output_are_made_once() {
        let told = |id: &str, state: &str, out: &str| step("make", state, out).with("id", id).with("kind", "step").with("verb", "run").with("title", "Ran");
        let mut conv = conversation(&[&J::obj().with("n", 1.).with("set", J::Arr(vec![told("a", "done", &numbered(1, 40)), told("b", "doing", &numbered(1, 9))])).text()]);
        let mut opened = Opened { steps: ["a".to_owned()].into(), ..Opened::default() };
        let mut cache = Cache::default();
        let mut boxes = |conv: &Conversation, opened: &Opened, width: f64| -> Vec<Rc<[BoxLine]>> { build(conv, &mut cache, opened, width, 0.).rows.into_iter().filter_map(|row| if let Body::Box { lines, .. } = row.body { Some(lines) } else { None }).collect() };
        let first = boxes(&conv, &opened, 700.);
        assert_eq!((first.len(), first[0].len(), first[1].len()), (2, FIT, LIVE));
        let same = |one: &[Rc<[BoxLine]>], other: &[Rc<[BoxLine]>]| one.iter().zip(other).map(|(one, other)| Rc::ptr_eq(one, other)).collect::<Vec<_>>();
        conv.apply(&J::parse(r#"{"n":2,"set":[{"id":"x","kind":"text","at":9,"text":"So."}]}"#).unwrap());
        assert_eq!(same(&boxes(&conv, &opened, 700.), &first), [true, true]);
        // One prints more, more is asked for of the other, the column is
        // another.
        conv.apply(&J::obj().with("n", 3.).with("set", J::Arr(vec![told("b", "doing", &numbered(1, 10))])));
        let grown = boxes(&conv, &opened, 700.);
        assert_eq!((same(&grown, &first), grown[1][LIVE - 1].text.as_str()), (vec![true, false], "test 10 ... ok"));
        opened.out.insert("a".into(), FIT + FIT_MORE);
        assert_eq!(boxes(&conv, &opened, 700.)[0].len(), 40);
        assert_eq!(same(&boxes(&conv, &opened, 500.), &grown), [false, false]);
        // Shut, nothing of it is kept.
        opened.steps.clear();
        boxes(&conv, &opened, 500.);
        assert_eq!(cache.boxes.len(), 1);
    }

    /// One press copies all of it, however little that is and however long it
    /// takes to come.
    #[cfg(target_os = "linux")]
    #[test]
    fn copy_asks_once_for_all_of_an_output_or_a_change_and_copies_what_comes() {
        use super::super::super::asking::tests::heard::{chat, hears};
        use super::super::super::view::{Hit, Want};
        let ran = J::obj().with("id", "a").with("kind", "step").with("verb", "run").with("title", "Ran").with("what", "make").with("state", "done").with("out", "the end").with("cut", 90_000.);
        // As Pi's was told before, with less of it than it says it has.
        let patch = "--- a/a.txt\n+++ b/a.txt\n@@ -0,0 +1,2 @@\n+one\n+two\n";
        let edited = J::obj().with("id", "b").with("kind", "step").with("verb", "edit").with("title", "Edited").with("what", "a.txt").with("state", "done").with("diff", patch).with("add", 900.).with("del", 0.);
        let mut talk = chat();
        hears(&mut talk, &[J::obj().with("n", 2.).with("set", J::Arr(vec![ran.clone(), edited.clone()])).text()]);
        let asks = |talk: &super::super::super::view::Talk| talk.asked.iter().filter(|(_, request)| request.str("do") == Some("item")).cloned().collect::<Vec<_>>();
        let copied = |talk: &super::super::super::view::Talk| talk.wants.iter().filter_map(|want| if let Want::Clipboard(words) = want { Some(words.clone()) } else { None }).collect::<Vec<_>>();
        for (n, item, words) in [(1, &ran, "the end"), (2, &edited, patch)] {
            let press = Hit::Act(Act::CopyOut(item.str("id").unwrap().into()));
            talk.press(&press);
            talk.press(&press);
            let asked = asks(&talk);
            assert_eq!((asked.len(), copied(&talk).len()), (1, n - 1));
            hears(&mut talk, &[J::obj().with("re", asked[0].0.as_str()).with("ok", true).with("item", item.clone()).text()]);
            assert_eq!((asks(&talk).len(), copied(&talk).last().map(String::as_str), copied(&talk).len()), (0, Some(words), n));
        }
        // All of it is here now: nothing more is asked for.
        talk.press(&Hit::Act(Act::CopyOut("a".into())));
        assert_eq!((asks(&talk).len(), copied(&talk).len()), (0, 3));
    }

    #[test]
    fn a_long_command_shows_its_beginning_and_folds_again() {
        let script = (1..=9).map(|n| format!("echo {n}")).collect::<Vec<_>>().join("\n");
        let (row, lines) = opened(step(&script, "done", "1\n"), |_| {}).unwrap();
        assert_eq!(lines.iter().map(|(sign, text)| (*sign, text.as_str())).collect::<Vec<_>>(), [(RAN, "$ echo 1"), (RAN, "  echo 2"), (RAN, "  echo 3"), (RAN, "  echo 4"), (CUT, "5 more lines"), (0, "1")]);
        assert_eq!((in_box(&row, 10. + 4. * 18. + 9.), in_box(&row, 10. + 9.)), (Some(Act::Whole("s".into())), None));
        let (row, lines) = opened(step(&script, "done", "1\n"), |opened| _ = opened.whole.insert("s".into())).unwrap();
        assert_eq!((lines.len(), lines[9].clone()), (11, (CUT, "Show Less".to_owned())));
        assert_eq!(in_box(&row, 10. + 9. * 18. + 9.), Some(Act::Whole("s".into())));
    }

    #[test]
    fn a_command_that_printed_nothing_says_so_and_one_cut_short_where_the_rest_is() {
        let said = |step: J| opened(step, |_| {}).map(|(_, lines)| lines);
        for (what, state, out, exit) in [("true", "done", "", 0.), ("false", "failed", "\n", 1.), ("false", "failed", "Exit code 1", 1.)] {
            assert_eq!(said(step(what, state, out).with("exit", exit)), Some(vec![(NOTHING, "No output.".to_owned())]), "{out:?}");
        }
        // How it ended stands in its own line, not once more over what it
        // printed, but where that says another thing.
        for (out, exit, line) in [("Exit code 127\n(eval):5: command not found: node", 127., "(eval):5: command not found: node"), ("Exit code 127", 1., "Exit code 127"), ("Exit code 12\nno", 1., "Exit code 12")] {
            assert_eq!(said(step("node -e 1", "failed", out).with("exit", exit)).unwrap()[0].1, line);
        }
        // Nothing is said of one that runs still, did not run or whose agent
        // does not tell what it printed.
        assert_eq!((said(step("true", "doing", "")), said(step("true", "refused", "")), said(J::obj().with("what", "true").with("state", "done"))), (None, None, None));
        let (row, lines) = opened(step("make", "done", "a\nb\n").with("log", "/orbit/tasks/7.txt"), |_| {}).unwrap();
        assert_eq!(lines[2], (CUT_SHORT, LOG.to_owned()));
        assert_eq!((in_box(&row, 10. + 2. * 18. + 9.), in_box(&row, 19.)), (Some(Act::CopyLog("s".into())), None));
    }
}
