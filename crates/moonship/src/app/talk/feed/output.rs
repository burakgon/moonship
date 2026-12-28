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

/// What a step printed, without the line its agent puts before that of how
/// it ended, where the step's own line says so.
pub fn said(item: &Item) -> &str {
    let out = item.str("out");
    match item.j.num("exit").and_then(|exit| out.strip_prefix(&format!("Exit code {exit}"))) {
        Some("") => "",
        Some(rest) => rest.strip_prefix('\n').unwrap_or(out),
        None => out,
    }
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
        Tops { ran, gap, more: 10. + 18. * if first { lines.len() } else { ran } as f64 + gap, over: more && !first }
    }

    /// Where line `k` is.
    pub fn line(&self, k: usize) -> f64 {
        10. + 18. * k as f64 + if k >= self.ran { self.gap + if self.over { 18. } else { 0. } } else { 0. }
    }
}

/// What a press at height `y` of the box under a step does: the rest of the
/// command shows, or more of what it printed; or the path is copied of the
/// file its agent keeps all of that in.
pub fn in_box(row: &Row, y: f64) -> Option<Act> {
    let Body::Box { lines, more, out } = &row.body else { return None };
    let tops = Tops::of(lines, more.is_some(), *out);
    let on = |top: f64| (top..top + 18.).contains(&y);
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

impl<'a> Builder<'a> {
    /// The box under a step: `ran` is its command, where that is not all in
    /// its line; `prints` where what it printed stands there, too.
    pub(super) fn output(&mut self, item: &'a Item, indent: f64, ran: Option<&str>, prints: bool) {
        let room = self.width - indent - 25.;
        let mut lines = vec![];
        if let Some(ran) = ran {
            let mut rows = command::rows(ran, room - 26.);
            let (more, whole) = (rows.len().saturating_sub(RAN_FIT), self.opened.whole.contains(&item.id));
            if more > 1 && !whole {
                rows.truncate(RAN_FIT);
            }
            lines.extend(rows.into_iter().map(|inks| BoxLine { text: inks.iter().map(|(words, _)| words.as_str()).collect(), inks, sign: RAN, ..BoxLine::default() }));
            if more > 1 {
                lines.push(note(if whole { "Show Less".into() } else { lines_of(more, "more") }, CUT));
            }
        }
        let (mut more, mut act, mut side) = (None, None, None);
        if prints {
            let dropped = item.j.num("cut").unwrap_or(0.) as u64;
            // What the program left out comes with a press, too; beyond what
            // it keeps there is no more.
            let asks = dropped > 0 && item.str("out").len() <= SENT;
            let run = item.str("verb") == "run";
            let (all, left) = self.printed(item, room - 26., run);
            side = Some(if run { Side::End } else { Side::Beginning });
            more = match left {
                0 if dropped == 0 || !run => None,
                n if n == 0 || run && asks => Some(format!("{} earlier", crate::app::attached::bytes(dropped))),
                n => Some(lines_of(n, if run { "earlier" } else { "more" })),
            };
            act = (left > 0 || asks || all.iter().any(|line| line.sign == BETWEEN)).then(|| Act::Out(item.id.clone()));
            lines.extend(all);
            if !item.str("log").is_empty() {
                lines.push(note(LOG.into(), CUT_SHORT));
            }
        } else if silent(item) {
            lines.push(note("No output.".into(), NOTHING));
        }
        let height = 20. + Tops::of(&lines, more.is_some(), side).gap + 18. * (lines.len() + usize::from(more.is_some())) as f64;
        self.y += 5.;
        self.push(item, 1, Kind::Box, height, indent + 25., room, Body::Box { lines, more, out: side }, act);
        self.y += 7.;
    }

    /// The rows of what a step printed that are in sight, and how many of its
    /// lines are left out before them, or behind those of what was read.
    fn printed(&self, item: &Item, width: f64, run: bool) -> (Vec<BoxLine>, usize) {
        let all = printed::lines(said(item));
        // Each with the line it is of.
        let rows: Vec<(usize, printed::Row)> = all.iter().enumerate().flat_map(|(k, line)| printed::wrap(line, width, usize::MAX).into_iter().map(move |row| (k, row))).collect();
        let shown = |rows: &[(usize, printed::Row)]| -> Vec<BoxLine> { rows.iter().map(|(_, look)| BoxLine { text: printed::words(look), look: look.clone(), ..BoxLine::default() }).collect() };
        let fit = self.opened.out.get(&item.id).copied().unwrap_or(FIT);
        // The line that says of one that is left out is as high as that.
        let skipped = Some(rows.len().saturating_sub(fit)).filter(|n| *n > 1).unwrap_or(0);
        if skipped == 0 {
            return (shown(&rows), 0);
        }
        if !run {
            return (shown(&rows[..rows.len() - skipped]), rows[rows.len() - 1].0 + 1 - rows[rows.len() - skipped].0);
        }
        let plain = |skipped: usize| (shown(&rows[skipped..]), rows[skipped - 1].0 + 1);
        if !mended::bad(&item.j) {
            return plain(skipped);
        }
        // Why it failed stands in sight, over its end.
        let words: Vec<String> = all.iter().map(printed::words).collect();
        let Some(why) = cause::of(&words) else { return plain(skipped) };
        let at = |line: usize| rows.partition_point(|(k, _)| *k < line);
        let (from, to) = (at(why.start), at(why.end).min(at(why.start) + FIT));
        if from >= skipped {
            return plain(skipped);
        }
        let from = if from == 1 { 0 } else { from };
        let last = if fit > FIT { skipped } else { rows.len() - LAST };
        if to + 1 >= last {
            return (shown(&rows[from..]), rows[from].0);
        }
        let mut seen = shown(&rows[from..to]);
        seen.push(note(lines_of(rows[last - 1].0 + 1 - rows[to].0, "more"), BETWEEN));
        seen.extend(shown(&rows[last..]));
        (seen, rows[from].0)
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
