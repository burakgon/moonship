//! Where in a line a search found what it looked for: the patterns of grep,
//! ripgrep and their like, as far as these agree with each other. A line is
//! gone through once, whatever the pattern, and one with a sign that is not
//! known here (a look ahead, a word said before) is given up: what was found
//! is shown without its marks then, and never with wrong ones.

/// How a pattern is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// As `grep` has it: `\|` and `\(` mean something, `|` and `(` do not.
    Basic,
    /// `grep -E`.
    Extended,
    /// `rg`, `ag`, `grep -P`.
    Perl,
    /// The very letters, `-F`.
    Plain,
}

/// What a pattern is asked besides.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asked {
    /// Capitals are the same as small letters.
    pub fold: bool,
    /// Whole words alone, or whole lines.
    pub word: bool,
    pub line: bool,
}

/// No pattern of more steps than these is followed, none with more groups in
/// one another, and none of more letters.
const STEPS: usize = 2_000;
const DEEP: usize = 40;
const LETTERS: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Of {
    Range(char, char),
    Word(bool),
    Digit(bool),
    Blank(bool),
    Letter,
    Upper,
    Lower,
    Sign,
}

/// Which letters fit at one place.
#[derive(Debug, Clone, PartialEq)]
struct Set {
    not: bool,
    of: Vec<Of>,
}

fn worded(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The one letter of `all`, where it is one.
fn alone(mut all: impl Iterator<Item = char>) -> Option<char> {
    all.next().filter(|_| all.next().is_none())
}

impl Set {
    fn has(&self, c: char) -> bool {
        let one = |of: &Of| match *of {
            Of::Range(from, to) => (from..=to).contains(&c),
            Of::Word(yes) => worded(c) == yes,
            Of::Digit(yes) => c.is_ascii_digit() == yes,
            Of::Blank(yes) => c.is_whitespace() == yes,
            Of::Letter => c.is_alphabetic(),
            Of::Upper => c.is_uppercase(),
            Of::Lower => c.is_lowercase(),
            Of::Sign => c.is_ascii_punctuation(),
        };
        self.of.iter().any(one) != self.not
    }
}

/// A place between two letters.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Edge {
    Start,
    End,
    /// Of a word, and none.
    Word,
    Within,
    /// Where a word begins, and where one ends.
    Opens,
    Closes,
    /// No letter of a word is before it, or behind it.
    Clear,
    Free,
}

#[derive(Debug, Clone, PartialEq)]
enum Tree {
    One(Set),
    At(Edge),
    Row(Vec<Tree>),
    Either(Vec<Tree>),
    Again { of: Box<Tree>, least: usize, most: Option<usize>, few: bool },
}

#[derive(Debug, Clone, PartialEq)]
enum Step {
    One(Set),
    At(Edge),
    /// Both ways, the first before the other.
    Either(usize, usize),
    To(usize),
    Done,
}

/// A pattern that can be looked for.
#[derive(Debug, Clone)]
pub struct Pattern {
    steps: Vec<Step>,
    /// The longest of all that begin at one place, as grep has it, and not
    /// the first that fits.
    longest: bool,
}

/// What a pattern says at one place.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sign {
    Open,
    Close,
    Or,
    /// `{`, of a number of times.
    Count,
    Many,
    More,
    Maybe,
    Any,
    Of,
    Start,
    End,
    /// A backslash and what is behind it.
    Named(char),
    Letter(char),
}

struct Reader<'a> {
    text: &'a [char],
    at: usize,
    how: Written,
    fold: bool,
    deep: usize,
}

impl Reader<'_> {
    /// The sign at this place, and how many letters it has.
    fn sign(&self) -> Option<(Sign, usize)> {
        let c = *self.text.get(self.at)?;
        let next = self.text.get(self.at + 1).copied();
        let basic = self.how == Written::Basic;
        if c == '\\' {
            let next = next?;
            let sign = match next {
                '(' if basic => Sign::Open,
                ')' if basic => Sign::Close,
                '|' if basic => Sign::Or,
                '{' if basic => Sign::Count,
                '+' if basic => Sign::More,
                '?' if basic => Sign::Maybe,
                next => Sign::Named(next),
            };
            return Some((sign, 2));
        }
        let sign = match c {
            '(' if !basic => Sign::Open,
            ')' if !basic => Sign::Close,
            '|' if !basic => Sign::Or,
            '{' if !basic => Sign::Count,
            '+' if !basic => Sign::More,
            '?' if !basic => Sign::Maybe,
            '*' => Sign::Many,
            '.' => Sign::Any,
            '[' => Sign::Of,
            '^' if !basic || self.begins() => Sign::Start,
            '$' if !basic || self.ends() => Sign::End,
            c => Sign::Letter(c),
        };
        Some((sign, 1))
    }

    /// Whether a part of a basic pattern begins here, where `^` is a place and
    /// `*` a letter; and whether one ends behind this letter.
    fn begins(&self) -> bool {
        self.at == 0 || matches!(self.text[..self.at], [.., '\\', '(' | '|'])
    }

    fn ends(&self) -> bool {
        matches!(self.text[self.at + 1..], [] | ['\\', ')' | '|', ..])
    }

    fn letter(&self, c: char) -> Tree {
        let mut set = Set { not: false, of: vec![Of::Range(c, c)] };
        self.both(&mut set);
        Tree::One(set)
    }

    /// The same letters large and small, where that makes no difference.
    fn both(&self, set: &mut Set) {
        if !self.fold {
            return;
        }
        let mut more = Vec::new();
        for of in &set.of {
            match *of {
                Of::Range(from, to) if from == to => {
                    let others = [alone(from.to_lowercase()), alone(from.to_uppercase())];
                    more.extend(others.into_iter().flatten().filter(|c| *c != from).map(|c| Of::Range(c, c)));
                }
                Of::Range(from, to) => {
                    for (small, large) in [(('a', 'z'), 'A'), (('A', 'Z'), 'a')] {
                        let (first, last) = (from.max(small.0), to.min(small.1));
                        if first <= last {
                            let moved = |c: char| char::from(c as u8 - small.0 as u8 + large as u8);
                            more.push(Of::Range(moved(first), moved(last)));
                        }
                    }
                }
                Of::Upper | Of::Lower => more.extend([Of::Upper, Of::Lower]),
                _ => {}
            }
        }
        set.of.extend(more);
    }

    fn either(&mut self) -> Option<Tree> {
        let mut ways = vec![self.row()?];
        while let Some((Sign::Or, wide)) = self.sign() {
            self.at += wide;
            ways.push(self.row()?);
        }
        Some(if ways.len() == 1 { ways.pop()? } else { Tree::Either(ways) })
    }

    fn row(&mut self) -> Option<Tree> {
        let mut row = Vec::new();
        while let Some((sign, wide)) = self.sign() {
            if matches!(sign, Sign::Or) || matches!(sign, Sign::Close) && self.deep > 0 {
                break;
            }
            let first = self.at == 0 || row.is_empty();
            let one = match sign {
                // Where nothing is before it, it stands for itself.
                Sign::Many | Sign::More | Sign::Maybe if first && self.how != Written::Perl => {
                    self.at += wide;
                    self.letter(match sign {
                        Sign::Many => '*',
                        Sign::More => '+',
                        _ => '?',
                    })
                }
                Sign::Many | Sign::More | Sign::Maybe | Sign::Or => return None,
                // A brace that counts nothing.
                Sign::Count => {
                    self.at += wide;
                    self.letter('{')
                }
                Sign::Close => {
                    self.at += wide;
                    self.letter(')')
                }
                Sign::Open => {
                    self.at += wide;
                    match self.group()? {
                        Some(tree) => tree,
                        None => continue,
                    }
                }
                Sign::Any => {
                    self.at += wide;
                    Tree::One(Set { not: true, of: Vec::new() })
                }
                Sign::Of => {
                    self.at += wide;
                    let mut set = self.set()?;
                    self.both(&mut set);
                    Tree::One(set)
                }
                Sign::Start => {
                    self.at += wide;
                    Tree::At(Edge::Start)
                }
                Sign::End => {
                    self.at += wide;
                    Tree::At(Edge::End)
                }
                Sign::Named(c) => {
                    self.at += wide;
                    self.named(c)?
                }
                Sign::Letter(c) => {
                    self.at += wide;
                    self.letter(c)
                }
            };
            let one = self.times(one)?;
            row.push(one);
        }
        Some(if row.len() == 1 { row.pop()? } else { Tree::Row(row) })
    }

    /// What a bracket holds, up to the one that closes it; none of one that
    /// only says how the rest is read (`(?i)`).
    fn group(&mut self) -> Option<Option<Tree>> {
        self.deep += 1;
        if self.deep > DEEP {
            return None;
        }
        let fold = self.fold;
        if self.how == Written::Perl && self.text.get(self.at) == Some(&'?') {
            self.at += 1;
            let rest = &self.text[self.at..];
            if let ['<', c, ..] | ['P', '<', c, ..] = rest
                && !matches!(*c, '=' | '!')
            {
                self.at += rest.iter().position(|c| *c == '>')? + 1;
            } else {
                let mut on = true;
                loop {
                    let c = *self.text.get(self.at)?;
                    self.at += 1;
                    match c {
                        'i' => self.fold = on,
                        // On one line these change nothing.
                        's' | 'm' | 'u' => {}
                        '-' => on = false,
                        ':' => break,
                        ')' => {
                            self.deep -= 1;
                            return Some(None);
                        }
                        _ => return None,
                    }
                }
            }
        }
        let tree = self.either()?;
        let Some((Sign::Close, wide)) = self.sign() else { return None };
        self.at += wide;
        self.deep -= 1;
        self.fold = fold;
        Some(Some(tree))
    }

    /// `one` as often as is said behind it.
    fn times(&mut self, mut one: Tree) -> Option<Tree> {
        loop {
            let Some((sign, wide)) = self.sign() else { return Some(one) };
            let (least, most) = match sign {
                Sign::Many => (0, None),
                Sign::More => (1, None),
                Sign::Maybe => (0, Some(1)),
                Sign::Count => match self.count(self.at + wide) {
                    Some((least, most, end)) => {
                        self.at = end - wide;
                        (least, most)
                    }
                    None => return Some(one),
                },
                _ => return Some(one),
            };
            self.at += wide;
            if most.is_some_and(|most| most < least) {
                return None;
            }
            let few = self.how == Written::Perl && self.text.get(self.at) == Some(&'?');
            self.at += usize::from(few);
            one = Tree::Again { of: Box::new(one), least, most, few };
        }
    }

    /// `2,5}` from `at` on: how often at least and at most, and where it ends.
    fn count(&self, at: usize) -> Option<(usize, Option<usize>, usize)> {
        let close: &[char] = if self.how == Written::Basic { &['\\', '}'] } else { &['}'] };
        let end = self.text[at..].windows(close.len()).position(|w| w == close)? + at;
        let said: String = self.text[at..end].iter().collect();
        let number = |text: &str| text.parse::<usize>().ok().filter(|n| *n <= STEPS && text.bytes().all(|b| b.is_ascii_digit()));
        let (least, most) = match said.split_once(',') {
            None => (number(&said)?, Some(number(&said)?)),
            Some((least, "")) => (number(least)?, None),
            Some(("", most)) => (0, Some(number(most)?)),
            Some((least, most)) => (number(least)?, Some(number(most)?)),
        };
        Some((least, most, end + close.len()))
    }

    /// What a letter behind a backslash stands for.
    fn named(&mut self, c: char) -> Option<Tree> {
        if let Some(of) = class(c) {
            return Some(Tree::One(Set { not: false, of: vec![of] }));
        }
        Some(match c {
            'b' => Tree::At(Edge::Word),
            'B' => Tree::At(Edge::Within),
            '<' => Tree::At(Edge::Opens),
            '>' => Tree::At(Edge::Closes),
            'A' if self.how == Written::Perl => Tree::At(Edge::Start),
            'z' | 'Z' if self.how == Written::Perl => Tree::At(Edge::End),
            _ if self.how == Written::Perl => self.letter(self.told(c)?),
            // Words that were found before are not looked for again.
            c if c.is_ascii_digit() => return None,
            c => self.letter(c),
        })
    }

    /// The one letter that a backslash and `c` are, where they are one.
    fn told(&self, c: char) -> Option<char> {
        match c {
            't' => Some('\t'),
            'n' => Some('\n'),
            'r' => Some('\r'),
            'f' => Some('\x0C'),
            'v' => Some('\x0B'),
            c if c.is_ascii_alphanumeric() => None,
            c => Some(c),
        }
    }

    /// The letters between `[` and `]`.
    fn set(&mut self) -> Option<Set> {
        let mut set = Set { not: false, of: Vec::new() };
        if self.text.get(self.at) == Some(&'^') {
            set.not = true;
            self.at += 1;
        }
        let mut first = true;
        loop {
            let c = *self.text.get(self.at)?;
            self.at += 1;
            match c {
                ']' if !first => return Some(set),
                '[' if matches!(self.text.get(self.at), Some(':')) => {
                    let end = self.text[self.at + 1..].windows(2).position(|w| w == [':', ']'])? + self.at + 1;
                    let name: String = self.text[self.at + 1..end].iter().collect();
                    self.at = end + 2;
                    set.of.extend(posix(&name)?);
                }
                '[' if matches!(self.text.get(self.at), Some('.' | '=')) => return None,
                c => {
                    let mut from = c;
                    if c == '\\' && self.how == Written::Perl {
                        let next = *self.text.get(self.at)?;
                        self.at += 1;
                        if let Some(of) = class(next) {
                            set.of.push(of);
                            first = false;
                            continue;
                        }
                        from = self.told(next)?;
                    }
                    let mut to = from;
                    if let ['-', last, ..] = self.text[self.at..]
                        && last != ']'
                    {
                        self.at += 2;
                        to = last;
                        if last == '\\' && self.how == Written::Perl {
                            to = self.told(*self.text.get(self.at)?)?;
                            self.at += 1;
                        }
                    }
                    if to < from {
                        return None;
                    }
                    set.of.push(Of::Range(from, to));
                }
            }
            first = false;
        }
    }
}

/// `\w` and its like.
fn class(c: char) -> Option<Of> {
    Some(match c {
        'w' => Of::Word(true),
        'W' => Of::Word(false),
        'd' => Of::Digit(true),
        'D' => Of::Digit(false),
        's' => Of::Blank(true),
        'S' => Of::Blank(false),
        _ => return None,
    })
}

/// `[:alpha:]` and its like.
fn posix(name: &str) -> Option<Vec<Of>> {
    Some(match name {
        "alpha" => vec![Of::Letter],
        "digit" => vec![Of::Digit(true)],
        "alnum" => vec![Of::Letter, Of::Digit(true)],
        "upper" => vec![Of::Upper],
        "lower" => vec![Of::Lower],
        "space" => vec![Of::Blank(true)],
        "blank" => vec![Of::Range(' ', ' '), Of::Range('\t', '\t')],
        "punct" => vec![Of::Sign],
        "word" => vec![Of::Word(true)],
        "xdigit" => vec![Of::Digit(true), Of::Range('a', 'f'), Of::Range('A', 'F')],
        _ => return None,
    })
}

/// The steps of a tree; none of more than are followed.
fn lay(tree: &Tree, steps: &mut Vec<Step>) -> Option<()> {
    if steps.len() > STEPS {
        return None;
    }
    match tree {
        Tree::One(set) => steps.push(Step::One(set.clone())),
        Tree::At(edge) => steps.push(Step::At(*edge)),
        Tree::Row(all) => {
            for one in all {
                lay(one, steps)?;
            }
        }
        Tree::Either(ways) => {
            let mut ends = Vec::new();
            for (n, way) in ways.iter().enumerate() {
                if n + 1 == ways.len() {
                    lay(way, steps)?;
                } else {
                    let fork = steps.len();
                    steps.push(Step::Done);
                    lay(way, steps)?;
                    ends.push(steps.len());
                    steps.push(Step::Done);
                    steps[fork] = Step::Either(fork + 1, steps.len());
                }
            }
            let to = steps.len();
            for end in ends {
                steps[end] = Step::To(to);
            }
        }
        Tree::Again { of, least, most, few } => {
            for _ in 0..*least {
                lay(of, steps)?;
            }
            let ways = |once: usize, on: usize| if *few { Step::Either(on, once) } else { Step::Either(once, on) };
            match most {
                None => {
                    let fork = steps.len();
                    steps.push(Step::Done);
                    lay(of, steps)?;
                    steps.push(Step::To(fork));
                    steps[fork] = ways(fork + 1, steps.len());
                }
                Some(most) => {
                    let mut forks = Vec::new();
                    for _ in *least..*most {
                        forks.push(steps.len());
                        steps.push(Step::Done);
                        lay(of, steps)?;
                    }
                    let on = steps.len();
                    for fork in forks {
                        steps[fork] = ways(fork + 1, on);
                    }
                }
            }
        }
    }
    (steps.len() <= STEPS).then_some(())
}

/// The places a search stands at, each with where it began.
#[derive(Default)]
struct Threads {
    all: Vec<(usize, usize)>,
    /// When each step was reached last.
    seen: Vec<usize>,
    turn: usize,
}

impl Threads {
    fn begin(&mut self, steps: usize) {
        self.all.clear();
        self.seen.resize(steps, 0);
        self.turn += 1;
    }
}

impl Pattern {
    /// What fits any of `patterns`; none where one of them has a sign that is
    /// not known here.
    pub fn new(patterns: &[String], how: Written, asked: Asked) -> Option<Pattern> {
        let mut ways = Vec::new();
        for pattern in patterns {
            let text: Vec<char> = pattern.chars().collect();
            if text.len() > LETTERS {
                return None;
            }
            let mut reader = Reader { text: &text, at: 0, how, fold: asked.fold, deep: 0 };
            ways.push(if how == Written::Plain {
                Tree::Row(text.iter().map(|c| reader.letter(*c)).collect())
            } else {
                let tree = reader.either()?;
                (reader.at == text.len()).then_some(tree)?
            });
        }
        let mut tree = if ways.len() == 1 { ways.pop()? } else { Tree::Either(ways) };
        if asked.line {
            tree = Tree::Row(vec![Tree::At(Edge::Start), tree, Tree::At(Edge::End)]);
        } else if asked.word {
            tree = Tree::Row(vec![Tree::At(Edge::Clear), tree, Tree::At(Edge::Free)]);
        }
        let mut steps = Vec::new();
        lay(&tree, &mut steps)?;
        steps.push(Step::Done);
        Some(Pattern { steps, longest: matches!(how, Written::Basic | Written::Extended) })
    }

    /// Where it stands in `line`, one after another, at most `most` of them,
    /// each with where it ends. `work` is what may be done for it still, in
    /// steps: with none left there is no more to say.
    pub fn marks(&self, line: &[char], most: usize, work: &mut usize) -> Vec<(usize, usize)> {
        let (mut marks, mut from) = (Vec::new(), 0);
        let (mut now, mut next) = (Threads::default(), Threads::default());
        while marks.len() < most
            && let Some((start, end)) = self.find(line, from, work, &mut now, &mut next)
        {
            if end > start {
                marks.push((start, end));
            }
            from = end.max(start + 1);
        }
        marks
    }

    fn find(&self, line: &[char], from: usize, work: &mut usize, now: &mut Threads, next: &mut Threads) -> Option<(usize, usize)> {
        let mut best: Option<(usize, usize)> = None;
        now.begin(self.steps.len());
        for at in from..=line.len() {
            if best.is_none() {
                self.stand(now, 0, at, line, at);
            }
            if now.all.is_empty() && best.is_some() {
                break;
            }
            *work = work.checked_sub(now.all.len() + 1)?;
            next.begin(self.steps.len());
            for n in 0..now.all.len() {
                let (step, start) = now.all[n];
                if best.is_some_and(|(first, _)| start > first) {
                    break;
                }
                match &self.steps[step] {
                    Step::One(set) if line.get(at).is_some_and(|c| set.has(*c)) => self.stand(next, step + 1, start, line, at + 1),
                    Step::Done => {
                        best = Some((start, at));
                        // Of what comes after it in rank nothing is wanted.
                        if !self.longest {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            std::mem::swap(now, next);
        }
        best
    }

    /// Stands at `step` and wherever one goes from there without a letter.
    fn stand(&self, all: &mut Threads, step: usize, start: usize, line: &[char], at: usize) {
        let mut ways = vec![step];
        while let Some(step) = ways.pop() {
            if std::mem::replace(&mut all.seen[step], all.turn) == all.turn {
                continue;
            }
            match &self.steps[step] {
                Step::To(to) => ways.push(*to),
                Step::Either(first, other) => ways.extend([*other, *first]),
                Step::At(edge) if holds(*edge, line, at) => ways.push(step + 1),
                Step::At(_) => {}
                Step::One(_) | Step::Done => all.all.push((step, start)),
            }
        }
    }
}

fn holds(edge: Edge, line: &[char], at: usize) -> bool {
    let before = at > 0 && worded(line[at - 1]);
    let behind = line.get(at).is_some_and(|c| worded(*c));
    match edge {
        Edge::Start => at == 0,
        Edge::End => at == line.len(),
        Edge::Word => before != behind,
        Edge::Within => before == behind,
        Edge::Opens => !before && behind,
        Edge::Closes => before && !behind,
        Edge::Clear => !before,
        Edge::Free => !behind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts of `line` that fit `pattern`, or "?" where it is not known.
    fn found(pattern: &str, how: Written, asked: Asked, line: &str) -> String {
        let Some(pattern) = Pattern::new(&[pattern.to_owned()], how, asked) else { return "?".into() };
        let line: Vec<char> = line.chars().collect();
        let marks = pattern.marks(&line, 20, &mut 1_000_000);
        marks.into_iter().map(|(from, to)| line[from..to].iter().collect::<String>()).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn a_pattern_is_found_as_its_program_finds_it() {
        use Written::*;
        let plain = Asked::default();
        let fold = Asked { fold: true, ..plain };
        for (pattern, how, asked, line, marks) in [
            ("needle", Basic, plain, "a needle in needles", "needle|needle"),
            // What means something in one means itself in the other.
            ("a|b", Basic, plain, "a|b a b", "a|b"),
            (r"a\|b", Basic, plain, "xaxb", "a|b"),
            ("a|b", Extended, plain, "xaxb", "a|b"),
            (r"fn \(new\|old\)(", Basic, plain, "fn old() fn new()", "fn old(|fn new("),
            ("foo(", Basic, plain, "foo(bar)", "foo("),
            ("a+", Basic, plain, "aa a+", "a+"),
            (r"a\+", Basic, plain, "aa a+", "aa|a"),
            ("*a", Basic, plain, "b*a", "*a"),
            (r"a\{2\}", Basic, plain, "aaa", "aa"),
            ("a^b$c", Basic, plain, "a^b$c", "a^b$c"),
            ("^a.*b$", Basic, plain, "axxb", "axxb"),
            ("^b", Basic, plain, "ab", ""),
            // The first that fits, or the longest.
            ("(a|ab)(c|bcd)?", Perl, plain, "abcd", "abcd"),
            ("a|ab", Perl, plain, "ab", "a"),
            ("a|ab", Extended, plain, "ab", "ab"),
            (r"<.+?>", Perl, plain, "<a><b>", "<a>|<b>"),
            (r"<.+>", Perl, plain, "<a><b>", "<a><b>"),
            (r"\bfn\s+\w+", Perl, plain, "pub fn  main_1() fnord", "fn  main_1"),
            (r"\d{2,}", Perl, plain, "1 22 333", "22|333"),
            (r"\d{,2}x", Perl, plain, "x 1x 123x", "x|1x|23x"),
            (r"[^\s=]+=", Perl, plain, "a b=c", "b="),
            (r"[]a-c-]+", Extended, plain, "x]b-d", "]b-"),
            (r"[[:upper:]][[:alnum:]_]*", Extended, plain, "let Orbit_2 = 1", "Orbit_2"),
            (r"[\w.]+@", Perl, plain, "to a.b@c", "a.b@"),
            (r"[\\]", Perl, plain, r"a\b", r"\"),
            (r"[\n]", Basic, plain, r"a\bn", r"\|n"),
            ("(?i)Fail(?:ed|ure)", Perl, plain, "FAILED failure", "FAILED|failure"),
            ("(?i:a)b", Perl, plain, "Ab aB ab", "Ab|ab"),
            ("(?P<name>x)y", Perl, plain, "xy", "xy"),
            (r"\{", Perl, plain, "a{b", "{"),
            ("x{", Perl, plain, "x{", "x{"),
            ("a**", Basic, plain, "aab", "aa"),
            ("(a*)*b", Perl, plain, "aaab", "aaab"),
            ("ÇİZ", Perl, fold, "çiz çİz", "çİz"),
            ("çiz", Plain, fold, "ÇIZ ÇiZ", "ÇIZ|ÇiZ"),
            ("Fail", Basic, fold, "fail FAIL", "fail|FAIL"),
            ("[a-f]+", Extended, fold, "xABy", "AB"),
            ("a.b*", Plain, plain, "a.b* axb", "a.b*"),
            ("run", Basic, Asked { word: true, ..plain }, "rerun run runs run_it", "run"),
            ("run", Basic, Asked { line: true, ..plain }, "run run", ""),
            ("run.*", Basic, Asked { line: true, ..plain }, "run run", "run run"),
            // What is not known is said, and nothing is made up.
            ("(?=a)b", Perl, plain, "b", "?"),
            ("(?<!a)b", Perl, plain, "b", "?"),
            (r"(a)\1", Perl, plain, "aa", "?"),
            (r"\(a\)\1", Basic, plain, "aa", "?"),
            (r"\p{L}", Perl, plain, "a", "?"),
            ("(a", Perl, plain, "(a", "?"),
            ("[a", Basic, plain, "[a", "?"),
            ("*a", Perl, plain, "*a", "?"),
            ("a{3,2}", Perl, plain, "aaa", "?"),
        ] {
            assert_eq!(found(pattern, how, asked, line), marks, "{pattern} in {line}");
        }
    }

    #[test]
    fn a_pattern_that_goes_all_ways_takes_no_longer_and_a_huge_one_is_given_up() {
        let line = "a".repeat(1_000);
        let line: Vec<char> = line.chars().collect();
        // Tried way after way, this one would never end.
        let slow = Pattern::new(&["(a*)*(a*)*(a|aa)*b".to_owned()], Written::Perl, Asked::default()).unwrap();
        let mut work = 1_000_000;
        assert!(slow.marks(&line, 20, &mut work).is_empty());
        assert!(work > 900_000 || work == 0, "{work}");
        // Of a line that leaves nothing to do the rest is not looked at.
        let mut little = 100;
        assert!(slow.marks(&line, 20, &mut little).is_empty());
        for huge in ["(((a{100}){100}){100}){100}", "a{2000}{2000}", &"(".repeat(200), &"a".repeat(5_000)] {
            assert!(Pattern::new(&[huge.to_owned()], Written::Perl, Asked::default()).is_none(), "{huge:.30}");
        }
    }
}
