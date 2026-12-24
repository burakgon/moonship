//! What a search (`| grep -E 'FAIL|ok'`) leaves in sight of how a tool ended:
//! worked out from what it looks for, where that is plain words, and held to
//! the lines with which that tool ends.

use super::ends::Tool;
use super::line::Sight;

/// Lines with which a tool ends, as it prints them: where all went well, and
/// each of those one of which it prints where something did not.
struct Ends {
    tool: Tool,
    well: &'static [&'static str],
    badly: &'static [&'static str],
}

const ENDS: [Ends; 3] = [
    // A program that ended without its line is told of among the errors alone.
    Ends { tool: Tool::CargoTest, well: &["test result: ok. 42 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.12s"], badly: &["error: test failed, to rerun pass `--lib`", "error: 2 targets failed:"] },
    // Whichever package failed, this stands at the end.
    Ends { tool: Tool::Go, well: &["ok  \tweb/retry\t0.012s"], badly: &["FAIL"] },
    // What went wrong beside the tests has a line of its own.
    Ends { tool: Tool::Vitest, well: &[" Test Files  5 passed (5)", "      Tests  42 passed (42)"], badly: &[" Test Files  1 failed | 4 passed (5)", "     Errors  1 error"] },
];

/// How much of it `search` leaves in sight, called with `rest`.
pub fn leaves(search: &str, rest: &[&str], tool: Option<Tool>) -> Sight {
    let short = |c: char| rest.iter().any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains(c));
    if short('q') || short('c') || short('l') || short('L') || rest.iter().any(|w| matches!(*w, "--quiet" | "--count" | "--files-with-matches")) {
        return Sight::Nothing;
    }
    // Not all lines that it finds, or not all of them, or more than those.
    if short('m') || short('o') || short('e') || short('f') || short('x') || short('w') || rest.iter().any(|w| w.starts_with("--") && !w.starts_with("--color") && *w != "--line-buffered") {
        return Sight::Some;
    }
    let Some(pattern) = rest.iter().find(|w| !w.starts_with('-') && !w.chars().all(|c| c.is_ascii_digit())) else { return Sight::Some };
    let looks = match search {
        _ if search == "fgrep" || short('F') => vec![Some(Look { from: false, to: false, text: (*pattern).to_owned() })],
        _ => looks(pattern, search != "grep" || short('E') || short('P')),
    };
    let same = |line: &str, look: &Look| if short('i') { look.finds(&line.to_lowercase(), &look.text.to_lowercase()) } else { look.finds(line, &look.text) };
    let Some(ends) = ENDS.iter().find(|ends| Some(ends.tool) == tool) else {
        // Of a script and of any other what it says of an error counts at least.
        return if !short('v') && looks.iter().flatten().any(|look| look.text.trim_matches([':', ' ']) == "error") { Sight::Errors } else { Sight::Some };
    };
    if short('v') {
        let mut lines = ends.well.iter().chain(ends.badly);
        return if lines.any(|line| looks.iter().any(|look| look.as_ref().is_none_or(|look| same(line, look)))) { Sight::Some } else { Sight::Whole };
    }
    if ends.badly.iter().all(|line| looks.iter().flatten().any(|look| same(line, look))) { Sight::Errors } else { Sight::Some }
}

/// Plain words that a search looks for, and whether a line has to begin or to
/// end with them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    pub from: bool,
    pub to: bool,
    pub text: String,
}

impl Look {
    fn finds(&self, line: &str, text: &str) -> bool {
        match (self.from, self.to) {
            (true, true) => line == text,
            (true, false) => line.starts_with(text),
            (false, true) => line.ends_with(text),
            (false, false) => line.contains(text),
        }
    }
}

/// A sign of a pattern: a letter that stands for itself, or one that does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sign {
    Letter(char),
    From,
    To,
    Or,
    Open,
    Close,
    /// More than plain words: `.`, `*`, `\s`, `[0-9]`.
    Other,
}

/// Each of what a pattern looks for, `a` and `b` of `a|b`, `ac` and `bc` of
/// `(a|b)c`; none in the place of one that is more than plain words. `more`
/// where the signs for that need no `\` before them, as with `grep -E`.
pub fn looks(pattern: &str, more: bool) -> Vec<Option<Look>> {
    let mut signs = Vec::new();
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        let (c, bare) = if c == '\\' { (chars.next().unwrap_or('\\'), false) } else { (c, true) };
        signs.push(match c {
            '|' if bare == more => Sign::Or,
            '(' if bare == more => Sign::Open,
            ')' if bare == more => Sign::Close,
            '+' | '?' | '{' | '}' if bare == more => Sign::Other,
            '^' if bare => Sign::From,
            '$' if bare => Sign::To,
            '.' | '*' | '[' | ']' if bare => Sign::Other,
            c if !bare && c.is_ascii_alphanumeric() => Sign::Other,
            c => Sign::Letter(c),
        });
    }
    // Each sign that parts it may double what there is to look for.
    if signs.iter().filter(|sign| **sign == Sign::Open).count() > 3 || signs.iter().filter(|sign| **sign == Sign::Or).count() > 40 {
        return vec![None];
    }
    parted(&signs).unwrap_or_default().iter().map(|signs| plain(signs)).collect()
}

/// `a|b` as `a` and `b`, `(a|b)c` as `ac` and `bc`; none where a sign that
/// opens something has none that closes it.
fn parted(signs: &[Sign]) -> Option<Vec<Vec<Sign>>> {
    let (mut deep, mut from, mut all) = (0, 0, Vec::new());
    for (at, sign) in signs.iter().enumerate() {
        match sign {
            Sign::Open => deep += 1,
            Sign::Close if deep == 0 => return None,
            Sign::Close => deep -= 1,
            Sign::Or if deep == 0 => {
                all.push(&signs[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    all.push(&signs[from..]);
    let mut out = Vec::new();
    for one in all {
        let Some(open) = one.iter().position(|sign| *sign == Sign::Open) else {
            out.push(one.to_vec());
            continue;
        };
        let mut deep = 0;
        let close = one.iter().position(|sign| {
            deep += i32::from(*sign == Sign::Open) - i32::from(*sign == Sign::Close);
            *sign == Sign::Close && deep == 0
        })?;
        for inner in parted(&one[open + 1..close])? {
            for after in parted(&one[close + 1..])? {
                out.push([&one[..open], &inner, &after].concat());
            }
        }
    }
    Some(out)
}

fn plain(signs: &[Sign]) -> Option<Look> {
    let mut look = Look::default();
    for (at, sign) in signs.iter().enumerate() {
        match sign {
            Sign::Letter(c) => look.text.push(*c),
            Sign::From if at == 0 => look.from = true,
            Sign::To if at + 1 == signs.len() => look.to = true,
            _ => return None,
        }
    }
    Some(look)
}
