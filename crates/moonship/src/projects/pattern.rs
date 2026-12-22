//! Regular expressions for Find in files and its Replace (0.31), read and
//! run here, the same on every computer: what the person sees found is
//! exactly what Replace changes. Run as a Pike machine over a line's
//! characters, which never backtracks: no pattern makes a search take
//! longer than the line's length times the pattern's.
//!
//! What it reads, as most tools write it: characters, `.`, classes as
//! `[a-z_]` and `[^0-9]`, `\d \w \s` and their capitals, `\b` and `\B`, `^`
//! and `$` at the line's ends, groups `(…)` and `(?:…)`, `|`, and `* + ?`
//! and `{n}`, `{n,}`, `{n,m}`, each lazy with a `?` after it. A
//! replacement names a group's text as `$1` (`$0` the whole), `$$` a `$`.

/// What a pattern may cost: its length, a count of a repeat, and the
/// steps of its program.
const LONGEST: usize = 1000;
const COUNT: u32 = 1000;
const STEPS: usize = 20_000;

/// Said when a pattern cannot be read, as the field says it.
pub const INVALID: &str = "Not a valid regular expression";
/// Said of a line a pattern takes too long on (0.31).
pub const TOO_LONG: &str = "This pattern takes too long";
/// The most steps a pattern takes on one line, where nothing smaller is
/// asked: a few tenths of a second at worst.
pub const STEPS_A_LINE: u64 = 20_000_000;

/// A pattern spent the steps it was allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLong;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Item {
    One(char),
    Range(char, char),
    Digit(bool),
    Word(bool),
    Space(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Class {
    items: Vec<Item>,
    not: bool,
}

#[derive(Clone, Debug)]
enum Node {
    Empty,
    Char(char),
    Any,
    Class(Class),
    Start,
    End,
    Boundary(bool),
    Group(Box<Node>, Option<usize>),
    Concat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat(Box<Node>, u32, Option<u32>, bool),
}

#[derive(Clone, Debug)]
enum Step {
    Char(char),
    Any,
    Class(Class),
    Start,
    End,
    Boundary(bool),
    /// Two ways on, the first preferred.
    Split(usize, usize),
    Jump(usize),
    Save(usize),
    Match,
}

/// A pattern made ready to run.
#[derive(Clone, Debug)]
pub struct Pattern {
    steps: Vec<Step>,
    groups: usize,
    case: bool,
}

struct Reader<'a> {
    chars: Vec<char>,
    at: usize,
    groups: usize,
    _text: &'a str,
}

/// Whether `c` is the character a pattern has, its case aside or not.
fn is(want: char, c: char, case: bool) -> bool {
    want == c || !case && crate::letters::same(want, c)
}

fn wordy(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Item {
    fn has(&self, c: char) -> bool {
        match *self {
            Item::One(one) => c == one,
            Item::Range(a, z) => (a..=z).contains(&c),
            Item::Digit(yes) => c.is_ascii_digit() == yes,
            Item::Word(yes) => wordy(c) == yes,
            Item::Space(yes) => c.is_whitespace() == yes,
        }
    }
}

impl Class {
    fn has(&self, c: char, case: bool) -> bool {
        let any = |c: char| self.items.iter().any(|item| item.has(c));
        // The other cases of an i are not all told by its own two.
        let i = |c: char| ['i', 'I', 'İ', 'ı'].into_iter().any(|i| any(i) && is(i, c, false));
        let found = any(c) || !case && (c.to_lowercase().any(any) || c.to_uppercase().any(any) || i(c));
        found != self.not
    }
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        Some(c)
    }

    fn eat(&mut self, c: char) -> bool {
        let here = self.peek() == Some(c);
        if here {
            self.at += 1;
        }
        here
    }

    fn alternation(&mut self) -> Result<Node, ()> {
        let mut ways = vec![self.sequence()?];
        while self.eat('|') {
            ways.push(self.sequence()?);
        }
        Ok(if ways.len() == 1 { ways.remove(0) } else { Node::Alt(ways) })
    }

    fn sequence(&mut self) -> Result<Node, ()> {
        let mut all = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.atom()?;
            all.push(self.repeat(atom)?);
        }
        Ok(match all.len() {
            0 => Node::Empty,
            1 => all.remove(0),
            _ => Node::Concat(all),
        })
    }

    fn count(&mut self) -> Option<u32> {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        let digits: String = self.chars[start..self.at].iter().collect();
        digits.parse().ok().filter(|n| *n <= COUNT)
    }

    fn repeat(&mut self, atom: Node) -> Result<Node, ()> {
        let (min, max) = match self.peek() {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            Some('{') => {
                let back = self.at;
                self.at += 1;
                let Some(min) = self.count() else {
                    // Not a count: a brace as it is.
                    self.at = back;
                    return Ok(atom);
                };
                let max = if self.eat(',') { if self.peek() == Some('}') { None } else { Some(self.count().ok_or(())?) } } else { Some(min) };
                if !self.eat('}') || max.is_some_and(|max| max < min) {
                    return Err(());
                }
                self.at -= 1;
                (min, max)
            }
            _ => return Ok(atom),
        };
        self.at += 1;
        if matches!(atom, Node::Start | Node::End | Node::Boundary(_) | Node::Empty) || matches!(self.peek(), Some('*' | '+')) {
            return Err(());
        }
        let greedy = !self.eat('?');
        Ok(Node::Repeat(Box::new(atom), min, max, greedy))
    }

    fn escaped(&mut self, class: bool) -> Result<Item, ()> {
        Ok(match self.next().ok_or(())? {
            'd' => Item::Digit(true),
            'D' => Item::Digit(false),
            'w' => Item::Word(true),
            'W' => Item::Word(false),
            's' => Item::Space(true),
            'S' => Item::Space(false),
            't' => Item::One('\t'),
            'n' => Item::One('\n'),
            'r' => Item::One('\r'),
            c if c.is_ascii_alphanumeric() && !class => return Err(()),
            c => Item::One(c),
        })
    }

    fn atom(&mut self) -> Result<Node, ()> {
        Ok(match self.next().ok_or(())? {
            '.' => Node::Any,
            '^' => Node::Start,
            '$' => Node::End,
            '(' => {
                let number = if self.eat('?') {
                    if !self.eat(':') {
                        return Err(());
                    }
                    None
                } else {
                    self.groups += 1;
                    Some(self.groups)
                };
                let inside = self.alternation()?;
                if !self.eat(')') {
                    return Err(());
                }
                Node::Group(Box::new(inside), number)
            }
            '[' => Node::Class(self.class()?),
            '\\' => match self.peek() {
                Some('b') => {
                    self.at += 1;
                    Node::Boundary(true)
                }
                Some('B') => {
                    self.at += 1;
                    Node::Boundary(false)
                }
                _ => match self.escaped(false)? {
                    Item::One(c) => Node::Char(c),
                    item => Node::Class(Class { items: vec![item], not: false }),
                },
            },
            ')' | '*' | '+' | '?' => return Err(()),
            c => Node::Char(c),
        })
    }

    fn class(&mut self) -> Result<Class, ()> {
        let not = self.eat('^');
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let c = self.next().ok_or(())?;
            if c == ']' && !first {
                break;
            }
            first = false;
            let item = if c == '\\' { self.escaped(true)? } else { Item::One(c) };
            match item {
                Item::One(a) if self.peek() == Some('-') && self.chars.get(self.at + 1).is_some_and(|n| *n != ']') => {
                    self.at += 1;
                    let z = match self.next().ok_or(())? {
                        '\\' => match self.escaped(true)? {
                            Item::One(z) => z,
                            _ => return Err(()),
                        },
                        z => z,
                    };
                    if z < a {
                        return Err(());
                    }
                    items.push(Item::Range(a, z));
                }
                item => items.push(item),
            }
        }
        Ok(Class { items, not })
    }
}

/// Writes a node's steps.
fn emit(node: &Node, steps: &mut Vec<Step>) -> Result<(), ()> {
    if steps.len() > STEPS {
        return Err(());
    }
    match node {
        Node::Empty => {}
        Node::Char(c) => steps.push(Step::Char(*c)),
        Node::Any => steps.push(Step::Any),
        Node::Class(class) => steps.push(Step::Class(class.clone())),
        Node::Start => steps.push(Step::Start),
        Node::End => steps.push(Step::End),
        Node::Boundary(yes) => steps.push(Step::Boundary(*yes)),
        Node::Group(inside, number) => {
            if let Some(n) = number {
                steps.push(Step::Save(n * 2));
            }
            emit(inside, steps)?;
            if let Some(n) = number {
                steps.push(Step::Save(n * 2 + 1));
            }
        }
        Node::Concat(all) => {
            for node in all {
                emit(node, steps)?;
            }
        }
        Node::Alt(ways) => {
            let mut jumps = Vec::new();
            for (i, way) in ways.iter().enumerate() {
                if i + 1 < ways.len() {
                    let split = steps.len();
                    steps.push(Step::Split(split + 1, 0));
                    emit(way, steps)?;
                    jumps.push(steps.len());
                    steps.push(Step::Jump(0));
                    let next = steps.len();
                    steps[split] = Step::Split(split + 1, next);
                } else {
                    emit(way, steps)?;
                }
            }
            let end = steps.len();
            for jump in jumps {
                steps[jump] = Step::Jump(end);
            }
        }
        Node::Repeat(inside, min, max, greedy) => {
            for _ in 0..*min {
                emit(inside, steps)?;
            }
            let way = |steps: &mut Vec<Step>, split: usize, body: usize, out: usize| {
                steps[split] = if *greedy { Step::Split(body, out) } else { Step::Split(out, body) };
            };
            match max {
                None => {
                    let split = steps.len();
                    steps.push(Step::Split(0, 0));
                    emit(inside, steps)?;
                    steps.push(Step::Jump(split));
                    let out = steps.len();
                    way(steps, split, split + 1, out);
                }
                Some(max) => {
                    let mut splits = Vec::new();
                    for _ in *min..*max {
                        splits.push(steps.len());
                        steps.push(Step::Split(0, 0));
                        emit(inside, steps)?;
                    }
                    let out = steps.len();
                    for split in splits {
                        way(steps, split, split + 1, out);
                    }
                }
            }
        }
    }
    if steps.len() > STEPS { Err(()) } else { Ok(()) }
}

/// The ways a run is on, each where it is in the program and the places
/// its groups began and ended, the one with most say first.
type Threads = Vec<(usize, Vec<usize>)>;

/// One run over a line: the steps each place reached already.
struct Run<'a> {
    pattern: &'a Pattern,
    line: &'a [char],
    seen: Vec<u32>,
    /// Steps still allowed: none left, the run stops (0.31).
    left: u64,
}

impl Run<'_> {
    /// Adds the way on from `pc` at `at`, through the steps that take no
    /// character, each once at a place (`mark`), the preferred way first;
    /// by a list of its own, never by calling itself, so that no pattern
    /// goes deep. False once its steps are spent.
    fn add(&mut self, list: &mut Threads, mark: u32, pc: usize, slots: Vec<usize>, at: usize) -> bool {
        let line = self.line;
        let mut ways = vec![(pc, slots)];
        while let Some((pc, mut slots)) = ways.pop() {
            if self.left == 0 {
                return false;
            }
            self.left -= 1;
            if self.seen[pc] == mark {
                continue;
            }
            self.seen[pc] = mark;
            match &self.pattern.steps[pc] {
                Step::Jump(to) => ways.push((*to, slots)),
                Step::Split(a, b) => {
                    // The first is taken first: it goes on top.
                    ways.push((*b, slots.clone()));
                    ways.push((*a, slots));
                }
                Step::Save(n) => {
                    if let Some(slot) = slots.get_mut(*n) {
                        *slot = at;
                    }
                    ways.push((pc + 1, slots));
                }
                Step::Start if at == 0 => ways.push((pc + 1, slots)),
                Step::End if at == line.len() => ways.push((pc + 1, slots)),
                Step::Boundary(yes) => {
                    let before = at > 0 && wordy(line[at - 1]);
                    let after = at < line.len() && wordy(line[at]);
                    if (before != after) == *yes {
                        ways.push((pc + 1, slots));
                    }
                }
                Step::Start | Step::End => {}
                _ => list.push((pc, slots)),
            }
        }
        true
    }
}

/// A match: where it is in the line, by bytes, and its groups' places.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub groups: Vec<Option<(usize, usize)>>,
}

impl Pattern {
    /// Reads a pattern: why not, in the person's words, where it cannot be.
    pub fn new(text: &str, case: bool) -> Result<Pattern, &'static str> {
        if text.is_empty() || text.len() > LONGEST {
            return Err(INVALID);
        }
        let mut reader = Reader { chars: text.chars().collect(), at: 0, groups: 0, _text: text };
        let node = reader.alternation().map_err(|()| INVALID)?;
        if reader.at != reader.chars.len() {
            return Err(INVALID);
        }
        let mut steps = vec![Step::Save(0)];
        emit(&node, &mut steps).map_err(|()| INVALID)?;
        steps.push(Step::Save(1));
        steps.push(Step::Match);
        Ok(Pattern { steps, groups: reader.groups, case })
    }

    /// The first match that begins at `from` or after, by characters: of
    /// those beginning first, the one the pattern prefers. Err once `left`
    /// steps are spent.
    fn first(&self, line: &[char], from: usize, left: &mut u64) -> Result<Option<Vec<usize>>, TooLong> {
        let unset = usize::MAX;
        let mut run = Run { pattern: self, line, seen: vec![0u32; self.steps.len()], left: *left };
        // The mark of the place the list `now` is at.
        let mut mark = 1u32;
        let (mut now, mut next): (Threads, Threads) = (Vec::new(), Vec::new());
        let mut matched: Option<Vec<usize>> = None;
        for at in from..=line.len() {
            if matched.is_none() && !run.add(&mut now, mark, 0, vec![unset; (self.groups + 1) * 2], at) {
                return Err(TooLong);
            }
            if now.is_empty() {
                break;
            }
            let ahead = mark + 1;
            let c = line.get(at).copied();
            for (pc, slots) in now.drain(..) {
                let takes = match &self.steps[pc] {
                    Step::Char(want) => c.is_some_and(|c| is(*want, c, self.case)),
                    Step::Any => c.is_some(),
                    Step::Class(class) => c.is_some_and(|c| class.has(c, self.case)),
                    Step::Match => {
                        matched = Some(slots);
                        // Those after it have less say: they go.
                        break;
                    }
                    _ => false,
                };
                if takes && !run.add(&mut next, ahead, pc + 1, slots, at + 1) {
                    return Err(TooLong);
                }
            }
            std::mem::swap(&mut now, &mut next);
            next.clear();
            mark = ahead;
        }
        *left = run.left;
        Ok(matched)
    }

    /// Every match in a line, one after another, none empty: by bytes.
    pub fn all(&self, line: &str) -> Vec<Found> {
        self.within(line, STEPS_A_LINE).unwrap_or_default()
    }

    /// The same in at most `steps` steps: none where the pattern takes
    /// longer on this line.
    pub fn within(&self, line: &str, mut steps: u64) -> Option<Vec<Found>> {
        let chars: Vec<char> = line.chars().collect();
        let mut bytes = Vec::with_capacity(chars.len() + 1);
        let mut at = 0;
        for c in &chars {
            bytes.push(at);
            at += c.len_utf8();
        }
        bytes.push(at);
        let mut found = Vec::new();
        let mut from = 0;
        while from <= chars.len() {
            let Some(slots) = self.first(&chars, from, &mut steps).ok()? else { break };
            let (start, end) = (slots[0], slots[1]);
            if end > start {
                let groups = (1..=self.groups).map(|n| {
                    let (a, z) = (slots[n * 2], slots[n * 2 + 1]);
                    (a != usize::MAX && z != usize::MAX && z >= a).then(|| (bytes[a], bytes[z]))
                }).collect();
                found.push(Found { start: bytes[start], end: bytes[end], groups });
                from = end;
            } else {
                from = start + 1;
            }
        }
        Some(found)
    }
}

/// What a match is replaced with: `$1`, `${1}`, `$0`, `$$` in `with` read
/// against the match's groups.
pub fn expand(with: &str, line: &str, found: &Found) -> String {
    let mut out = String::new();
    let mut rest = with.chars().peekable();
    while let Some(c) = rest.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match rest.peek().copied() {
            Some('$') => {
                rest.next();
                out.push('$');
            }
            Some(d) if d.is_ascii_digit() => {
                rest.next();
                let n = d.to_digit(10).unwrap_or(0) as usize;
                let span = if n == 0 { Some((found.start, found.end)) } else { found.groups.get(n - 1).copied().flatten() };
                if let Some((a, z)) = span {
                    out.push_str(line.get(a..z).unwrap_or_default());
                }
            }
            _ => out.push('$'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(pattern: &str, case: bool, line: &str) -> Vec<&'static str> {
        let p = Pattern::new(pattern, case).unwrap();
        p.all(line).into_iter().map(|f| &*Box::leak(line[f.start..f.end].to_owned().into_boxed_str())).collect()
    }

    #[test]
    fn a_pattern_finds_what_the_tools_find_and_never_backtracks() {
        assert_eq!(spans(r"sock\w+", true, "let socket = sockets(); sock"), ["socket", "sockets"]);
        assert_eq!(spans("a|ab", true, "ab"), ["a"]);
        assert_eq!(spans("(?:ab)+?", true, "ababab"), ["ab", "ab", "ab"]);
        assert_eq!(spans(r"\bİş\b", false, "iş İŞ işte"), ["iş", "İŞ"]);
        assert_eq!(spans("ışık", false, "IŞIK ışık isik"), ["IŞIK", "ışık"]);
        assert_eq!(spans("k[ı]r|[İ]ş", false, "KIR kır kir iş İŞ"), ["KIR", "kır", "iş", "İŞ"]);
        assert_eq!(spans("k[^ı]r", false, "KIR kır kir KİR"), ["kir", "KİR"]);
        assert_eq!(spans("[^a-c]{2,3}", true, "abxyzwq"), ["xyz", "wq"]);
        assert_eq!(spans("^a|b$", true, "aab"), ["a", "b"]);
        assert_eq!(spans("x*", true, "abc"), Vec::<&str>::new());
        // A pattern that is exponential for a backtracker is a line long.
        let long = "a".repeat(5000);
        assert!(spans("(a*)*b", true, &long).is_empty());
        for bad in ["(", "a)", "[z-a]", "*a", "a{3,1}", r"\q", "(?x)", "a**"] {
            assert!(Pattern::new(bad, true).is_err(), "{bad}");
        }
        // At the size limit, on a long line: its steps run out, and it
        // says so; on a small stack, as nothing goes deep.
        let heavy = Pattern::new("(?:(?:a?){10}){600}", true).unwrap();
        let line = "a".repeat(3000);
        let begun = std::time::Instant::now();
        let ran = std::thread::Builder::new().stack_size(128 << 10).spawn(move || heavy.within(&line, 2_000_000)).unwrap().join().unwrap();
        assert_eq!(ran, None);
        assert!(begun.elapsed() < std::time::Duration::from_secs(5), "{:?}", begun.elapsed());
        let p = Pattern::new(r"(\w+)=(\d+)", true).unwrap();
        let line = "x=12 y=7";
        let found = p.all(line);
        assert_eq!(expand("$2:$1 $$ $0", line, &found[1]), "7:y $ y=7");
    }
}
