//! What stands in a field's words with a name of its own, and is drawn as
//! one (`multiline::pieces`): a file or a folder after an "@", a command or a
//! skill after a "/", and a conversation as a message names it. The words are
//! what the agent reads, and stay as they were written.

use super::chips;
use super::composer::Press;
use super::elsewhere::Elsewhere;
use super::placed::{Mark, Which};
use super::slash::{self, Facts, Told};
use super::view::{Talk, Want};
use crate::agents::Agent;
use crate::app::{
    icons::Icon,
    multiline::{
        Editor, code,
        pieces::{Names, Piece, Sort},
    },
    sidebar::Rect,
};
use crate::chat::js::J;
use crate::review::files::Catalog;
use std::{cell::RefCell, collections::HashMap, ops::Range, sync::Arc};

/// A text longer than this is not looked through for them, and no more than
/// so many names are looked for among the files.
const LONG: usize = 200 << 10;
const MOST: usize = 500;
/// So many files of one text are told apart where they have one name.
const TOLD_APART: usize = 64;
/// What may stand before the sign of a name, but for a blank, and behind a
/// name without being of it.
const OPENS: [char; 8] = ['(', '[', '{', '"', '\'', '“', '‘', '«'];
const ENDS: [char; 15] = [',', '.', ';', ':', '!', '?', ')', ']', '}', '"', '\'', '”', '’', '»', '…'];

/// The files and folders that can be named in a field: those of the chat's
/// folder, or of where new work starts.
#[derive(Debug, Clone)]
pub enum Paths {
    Read(Arc<Catalog>),
    Of(Arc<Vec<String>>),
}

impl Paths {
    fn all(&self) -> &[String] {
        match self {
            Paths::Read(catalog) => &catalog.paths,
            Paths::Of(paths) => paths,
        }
    }

    fn same(&self, other: &Paths) -> bool {
        match (self, other) {
            (Paths::Read(one), Paths::Read(other)) => Arc::ptr_eq(one, other),
            (Paths::Of(one), Paths::Of(other)) => Arc::ptr_eq(one, other),
            _ => false,
        }
    }
}

/// A command there is: what it does, the file that says so, and whether it is
/// one the agent can be told of within a message too.
#[derive(Debug, Clone, PartialEq)]
struct Command {
    name: String,
    about: String,
    file: Option<String>,
    within: bool,
}

/// What a press on one opens.
#[derive(Debug, Clone, PartialEq)]
pub enum Opens {
    /// A file by its way from the chat's folder, at a line or 0.
    File(String, usize),
    Folder(String),
    /// The file that says what a command does.
    Said(String),
    Talk(Talked),
    /// What goes with the message at this place, by the words of that.
    Placed(String),
    /// The key of this name.
    Key(String),
}

/// What is known, where a field stands, of what its words may name.
#[derive(Debug, Clone, Default)]
pub struct Known {
    paths: Option<Paths>,
    /// The whole path of the folder they are in.
    folder: String,
    commands: Vec<Command>,
    /// The places of what goes with the message.
    marks: Vec<Mark>,
    /// The names looked for among the files, and what each is.
    looked: RefCell<HashMap<String, Option<Sort>>>,
    /// What lies outside of that folder on this computer, and how much of it
    /// was found as this was told.
    elsewhere: Option<Elsewhere>,
    found: u64,
}

impl Known {
    /// What there is now; none where it is what `before` has already.
    pub fn anew(before: &Known, paths: Option<Paths>, folder: &str, told: &[Told], facts: Option<&Facts<'_>>, elsewhere: Option<&Elsewhere>) -> Option<Known> {
        let commands = facts.map_or_else(Vec::new, |facts| {
            let within: Vec<String> = slash::within(told, facts, "").into_iter().filter(|row| !row.puts.is_empty()).map(|row| row.name).collect();
            slash::offered(told, facts, "").into_iter().map(|row| Command { within: within.contains(&row.name), about: row.says().to_owned(), name: row.name, file: row.file }).collect()
        });
        let same = match (&before.paths, &paths) {
            (Some(before), Some(paths)) => before.same(paths),
            (None, None) => true,
            _ => false,
        };
        let found = elsewhere.map_or(0, Elsewhere::found);
        let same = same && before.elsewhere.is_some() == elsewhere.is_some() && before.found == found;
        (!same || before.folder != folder || before.commands != commands).then(|| Known { paths, folder: folder.to_owned(), commands, marks: before.marks.clone(), looked: RefCell::default(), elsewhere: elsewhere.cloned(), found })
    }

    /// How much was found elsewhere on this computer as it was told.
    pub fn found(&self) -> u64 {
        self.found
    }

    /// The same with the places there are now of what goes with the message;
    /// none where it has those already.
    pub fn placed(&self, marks: Vec<Mark>) -> Option<Known> {
        (self.marks != marks).then(|| Known { marks, ..self.clone() })
    }

    /// The file or folder of this name, by its way from the folder.
    fn named(&self, name: &str) -> Option<(String, Sort)> {
        let within = if self.folder.is_empty() { None } else { name.strip_prefix(self.folder.as_str()).and_then(|way| way.strip_prefix('/')) };
        if within.is_none() && Elsewhere::takes(name) {
            return Some((name.to_owned(), self.elsewhere.as_ref()?.at(name)?));
        }
        let way = within.or_else(|| name.strip_prefix("./")).unwrap_or(name);
        let all = self.paths.as_ref()?.all();
        let mut looked = self.looked.borrow_mut();
        let sort = match looked.get(way) {
            Some(sort) => *sort,
            None if way.is_empty() || looked.len() >= MOST => return None,
            None => {
                // A folder is there with its "/", and may be named without.
                let bare = way.trim_end_matches('/');
                let is = |path: &&String| path.strip_prefix(bare).is_some_and(|rest| rest == "/" || rest.is_empty() && bare == way);
                let sort = all.iter().find(is).map(|path| if path.ends_with('/') { Sort::Folder } else { Sort::File });
                looked.insert(way.to_owned(), sort);
                sort
            }
        }?;
        Some((way.to_owned(), sort))
    }

    /// The file a word that begins with an "@" names, with the lines of it,
    /// and how much of the word that is.
    fn file<'w>(&self, word: &'w str) -> Option<(usize, File<'w>)> {
        let rest = word.strip_prefix('@')?;
        let of = |name: &'w str| {
            if let Some((way, sort)) = self.named(name) {
                return Some(File { way, sort, lines: "" });
            }
            let (bare, lines) = with_lines(name);
            let (way, sort) = self.named(bare).filter(|(_, sort)| !lines.is_empty() && *sort == Sort::File)?;
            Some(File { way, sort, lines })
        };
        // Its path has a blank in it.
        if let Some(quoted) = rest.strip_prefix('"') {
            let name = &quoted[..quoted.find('"')?];
            return Some((name.len() + 3, of(name)?));
        }
        let mut name = &rest[..rest.find(char::is_whitespace).unwrap_or(rest.len())];
        loop {
            if let Some(file) = of(name) {
                return Some((name.len() + 1, file));
            }
            name = name.strip_suffix(ENDS)?;
        }
    }

    /// The command a word that begins with a "/" names.
    fn command(&self, word: &str, first: bool) -> Option<&Command> {
        let name = word[1..].find(|c: char| !(c.is_alphanumeric() || "-_:.".contains(c))).map_or(word, |end| &word[..=end]);
        let of = |name: &str| self.commands.iter().find(|command| command.name == name && (first || command.within));
        // What goes on behind it, as a path does, is no name of one.
        if word[name.len()..].starts_with('/') {
            return None;
        }
        of(name).or_else(|| of(name.trim_end_matches(['.', ':'])))
    }

    /// The thing that begins at `at` in the line that ends at `end`.
    fn begins(&self, text: &str, at: usize, end: usize) -> Option<Piece> {
        let words = &text[at..end];
        let piece = |long: usize, sort: Sort, name: String, whole: String| Piece { at: at..at + long, sort, name, whole };
        match words.as_bytes()[0] {
            b'@' => {
                let (long, file) = self.file(words)?;
                Some(piece(long, file.sort, format!("{}{}", last(&file.way, 1), file.lines), file.whole()))
            }
            b'/' => {
                let command = self.command(words, text[..at].trim().is_empty())?;
                Some(piece(command.name.len(), Sort::Skill, command.name.clone(), command.about.clone()))
            }
            _ => {
                let worded = Worded::read(words)?;
                let (sort, says) = worded.is()?;
                Some(piece(worded.long, sort, worded.name.to_owned(), says))
            }
        }
    }

    /// What a press on the thing these words are opens.
    pub fn opens(&self, words: &str) -> Option<Opens> {
        if let Some(name) = super::keyed::named(words) {
            return Some(Opens::Key(name.to_owned()));
        }
        match words.as_bytes().first()? {
            b'@' => {
                let (_, file) = self.file(words)?;
                let line = file.line();
                Some(if file.sort == Sort::Folder { Opens::Folder(file.way) } else { Opens::File(file.way, line) })
            }
            b'/' => Some(Opens::Said(self.command(words, true)?.file.clone()?)),
            b'[' => Some(Opens::Placed(words.to_owned())),
            _ => Talked::read(words).map(Opens::Talk),
        }
    }
}

/// A file as a word names it: its way from the folder, and its lines as they
/// were written, `:12-30` or `#L12-30`.
struct File<'w> {
    way: String,
    sort: Sort,
    lines: &'w str,
}

impl File<'_> {
    /// All of it, as it was named.
    fn whole(&self) -> String {
        format!("{}{}", self.way, self.lines)
    }

    fn line(&self) -> usize {
        self.lines.trim_start_matches([':', '#', 'L']).split(|c: char| !c.is_ascii_digit()).next().and_then(|line| line.parse().ok()).unwrap_or(0)
    }
}

/// The last `parts` of a path; a folder's with its "/".
fn last(path: &str, parts: usize) -> &str {
    let bare = path.trim_end_matches('/');
    let from = bare.rmatch_indices('/').nth(parts.max(1) - 1).map_or(0, |(at, _)| at + 1);
    &path[from..]
}

/// A name without the lines behind it, and those: `:12`, `:12-30`, `:12:5`,
/// `#L12`, `#L12-30`, `#L12-L30`.
pub(super) fn with_lines(name: &str) -> (&str, &str) {
    let of_a_line = |c: char| c.is_ascii_digit() || matches!(c, ':' | '-' | 'L' | '#');
    let from = name.trim_end_matches(of_a_line).len();
    let from = name[from..].find([':', '#']).map_or(name.len(), |at| from + at);
    let lines = &name[from..];
    let numbers = lines.strip_prefix("#L").or_else(|| lines.strip_prefix(':')).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()) && rest.ends_with(|c: char| c.is_ascii_digit()));
    if numbers { (&name[..from], lines) } else { (name, "") }
}

/// What of a text is words: each line outside its blocks of code, without
/// what stands between ticks.
fn words_of(text: &str) -> Vec<Range<usize>> {
    let mut words = Vec::new();
    let (mut blocks, mut start) = (code::blocks(text).into_iter().peekable(), 0);
    for line in text.split_inclusive('\n') {
        let (from, end) = (start, start + line.trim_end_matches('\n').len());
        start += line.len();
        while blocks.next_if(|block| block.end() < from).is_some() {}
        if blocks.peek().is_none_or(|block| block.opens.start > from) {
            outside_ticks(text, from..end, &mut words);
        }
    }
    words
}

/// The parts of a line that do not stand between two rows of as many ticks.
fn outside_ticks(text: &str, line: Range<usize>, words: &mut Vec<Range<usize>>) {
    let row = |at: usize| text[at..line.end].len() - text[at..line.end].trim_start_matches('`').len();
    let (mut from, mut at) = (line.start, line.start);
    while let Some(opens) = text[at..line.end].find('`').map(|tick| at + tick) {
        let long = row(opens);
        let mut next = opens + long;
        let closes = loop {
            let Some(tick) = text[next..line.end].find('`').map(|tick| next + tick) else { break None };
            let row = row(tick);
            next = tick + row;
            if row == long {
                break Some(next);
            }
        };
        at = closes.unwrap_or(opens + long);
        if closes.is_some() {
            words.push(from..opens);
            from = at;
        }
    }
    words.push(from..line.end);
}

/// Files of one name are called with the folder each is in too, as far as it
/// takes to tell them apart.
fn tell_apart(found: &mut [Piece], text: &str) {
    let named = |piece: &Piece| matches!(piece.sort, Sort::File | Sort::Folder) && text[piece.at.start..].starts_with('@');
    let files: Vec<usize> = (0..found.len()).filter(|&n| named(&found[n])).take(TOLD_APART + 1).collect();
    if files.len() > TOLD_APART {
        return;
    }
    let ways: Vec<(String, String)> = files.iter().map(|&n| { let (way, lines) = with_lines(&found[n].whole); (way.to_owned(), lines.to_owned()) }).collect();
    for (k, &n) in files.iter().enumerate() {
        let (way, lines) = &ways[k];
        let most = way.trim_end_matches('/').matches('/').count() + 1;
        let alone = |parts: &usize| ways.iter().all(|(other, _)| other == way || last(other, *parts) != last(way, *parts));
        found[n].name = format!("{}{lines}", last(way, (1..most).find(alone).unwrap_or(most)));
    }
}

impl Names for Known {
    fn pieces(&self, text: &str) -> Vec<Piece> {
        const SIGNS: [char; 5] = ['@', '/', '“', '[', '⟦'];
        if text.len() > LONG || !text.contains(SIGNS) {
            return Vec::new();
        }
        // Each has one place, also right behind a word; a key may be named
        // again.
        let most = |mark: &Mark| if mark.sort == Sort::Key { MOST } else { 1 };
        let places: Vec<(usize, &Mark)> = self.marks.iter().flat_map(|mark| text.match_indices(&mark.words).take(most(mark)).map(move |(at, _)| (at, mark))).collect();
        let mut found = Vec::new();
        for words in words_of(text) {
            let mut at = words.start;
            while let Some(sign) = text[at..words.end].find(SIGNS).map(|sign| at + sign) {
                if let Some((_, mark)) = places.iter().find(|(place, mark)| *place == sign && sign + mark.words.len() <= words.end) {
                    at = sign + mark.words.len();
                    found.push(Piece { at: sign..at, sort: mark.sort, name: mark.name().to_owned(), whole: mark.whole.clone() });
                    continue;
                }
                let begins = text[words.start..sign].chars().next_back().map_or(words.start == 0 || !text[..words.start].ends_with('`'), |before| before.is_whitespace() || OPENS.contains(&before));
                match if begins { self.begins(text, sign, words.end) } else { None } {
                    Some(piece) => {
                        at = piece.at.end;
                        found.push(piece);
                    }
                    None => at = sign + text[sign..].chars().next().map_or(1, char::len_utf8),
                }
            }
        }
        tell_apart(&mut found, text);
        found
    }
}

/// A conversation as a message names it, alike in every client: its name in
/// curly quotes, and the command that reads it, which the agent runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Talked {
    pub name: String,
    /// The computer it is on, where that is another than the message's.
    pub on: Option<String>,
    pub agent: String,
    pub session: String,
}

/// A word of a command, in quotes where it has a blank.
pub fn one_word(word: &str) -> String {
    if word.contains(char::is_whitespace) { format!("'{word}'") } else { word.to_owned() }
}

/// What a message calls by its name and says how to reach, alike in every
/// client: the name in curly quotes, and the command an agent runs for it.
struct Worded<'w> {
    name: &'w str,
    command: &'w str,
    /// How much of the words it is.
    long: usize,
}

impl<'w> Worded<'w> {
    /// The one that `words` begin with.
    fn read(words: &'w str) -> Option<Worded<'w>> {
        const BETWEEN: &str = "” (moonship ";
        let (name, command) = words.strip_prefix('“')?.split_once(BETWEEN)?;
        let (command, _) = command.split_once(')')?;
        let plain = !name.is_empty() && !name.contains(['“', '”', '\n']) && !command.contains('\n');
        plain.then(|| Worded { name, command, long: '“'.len_utf8() + name.len() + BETWEEN.len() + command.len() + 1 })
    }

    /// The computer its command names, and the rest of it.
    fn on(&self) -> Option<(Option<&'w str>, &'w str)> {
        let Some(rest) = self.command.strip_prefix("--on ") else { return Some((None, self.command)) };
        let (on, rest) = match rest.strip_prefix('\'') {
            Some(rest) => rest.split_once('\'')?,
            None => rest.split_at(rest.find(' ').unwrap_or(rest.len())),
        };
        (!on.is_empty()).then_some((Some(on), rest.trim_start()))
    }

    /// What it is, and what is said of it to who points at it; none where its
    /// command is none of those.
    fn is(&self) -> Option<(Sort, String)> {
        if let Some(talked) = self.talked() {
            return Some((Sort::Talk(Icon::agent(&talked.agent)), talked.says()));
        }
        match self.on()? {
            (Some(on), "") => Some((Sort::Computer, format!("{on}, one of your computers"))),
            (None, rest) => {
                let agent = rest.strip_prefix("ask ").filter(|agent| plain(agent))?;
                Some((Sort::Agent(Icon::agent(agent.split('@').next().unwrap_or_default())), format!("{}, an agent that can be asked", self.name)))
            }
            _ => None,
        }
    }

    /// The conversation it is.
    fn talked(&self) -> Option<Talked> {
        let (on, read) = self.on()?;
        let (agent, session) = read.strip_prefix("chat read ")?.split_once(':')?;
        (plain(agent) && plain(session)).then(|| Talked { name: self.name.to_owned(), on: on.map(str::to_owned), agent: agent.to_owned(), session: session.to_owned() })
    }
}

/// Whether a word is one that a command takes as it is.
fn plain(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@'))
}

/// So much of a conversation's name is said in a message.
const NAMED: usize = 80;

impl Talked {
    /// How a message says it.
    pub fn words(&self) -> String {
        let name = self.name.split_whitespace().collect::<Vec<_>>().join(" ").replace(['“', '”'], "\"");
        let name = match name.char_indices().nth(NAMED) {
            Some((end, _)) => format!("{}…", name[..end].trim_end()),
            None if name.is_empty() => "A conversation".into(),
            None => name,
        };
        let on = self.on.as_ref().map_or(String::new(), |on| format!("--on {} ", one_word(on)));
        format!("“{name}” (moonship {on}chat read {}:{})", self.agent, self.session)
    }

    /// The one that `words` begin with.
    pub fn read(words: &str) -> Option<Talked> {
        Worded::read(words)?.talked()
    }

    /// `text` as it goes into a message for `computer`: a link to a
    /// conversation of that one, copied here, is read there without a way to
    /// it.
    pub fn told_on(text: &str, computer: &str) -> Option<String> {
        let mut told = String::new();
        let mut from = 0;
        for (at, _) in text.match_indices('“').filter(|_| text.len() <= LONG) {
            let there = Worded::read(&text[at..]).filter(|worded| at >= from && worded.on().is_some_and(|(on, _)| on == Some(computer)));
            if let Some((long, talked)) = there.and_then(|worded| Some((worded.long, worded.talked()?))) {
                told.push_str(&text[from..at]);
                told.push_str(&Talked { on: None, ..talked }.words());
                from = at + long;
            }
        }
        (from > 0).then(|| told + &text[from..])
    }

    /// What is said of it to who points at it.
    fn says(&self) -> String {
        let with = Agent::offered(&self.agent).map_or(String::new(), |agent| format!(" with {}", agent.title()));
        let on = self.on.as_ref().map_or(String::new(), |on| format!(" on {on}"));
        format!("Open this conversation{with}{on}")
    }
}

/// The things in a field's words, for the control channel: where each is, what
/// it is, how it is called and what stands in the words for it.
pub fn describe(editor: &Editor, field: Rect, out: &mut String) {
    use std::fmt::Write as _;
    for (thing, r) in editor.things_in(field) {
        let sort = match thing.sort {
            Sort::File => "file",
            Sort::Folder => "folder",
            Sort::Skill => "skill",
            Sort::Talk(_) => "talk",
            Sort::Agent(_) => "agent",
            Sort::Computer => "computer",
            Sort::Picture => "picture",
            Sort::Quote => "quote",
            Sort::Terminal => "terminal",
            Sort::Key => "key",
        };
        let words = editor.field.value.get(thing.at.clone()).unwrap_or_default();
        let _ = writeln!(out, "field-thing {sort} {} {} {} {} {} | {words}", r.x, r.y, r.width, r.height, thing.name);
    }
}

impl Talk {
    /// Tells the field what its words may name now.
    pub(super) fn knows_names(&mut self) {
        let paths = self.files.clone().map(Paths::Read);
        let facts = Facts { agent: self.conv.hello.str("agent").unwrap_or_default(), state: &self.conv.state };
        self.composer.knows(paths, self.conv.folder().trim_end_matches('/'), Some(&facts));
    }

    /// Tells it what was found elsewhere on this computer since; whether
    /// something was.
    pub(super) fn elsewhere_came(&mut self) -> bool {
        let came = self.composer.found_elsewhere();
        if came {
            self.knows_names();
        }
        came
    }

    /// Whether its words name files and nobody has told of those that are
    /// there: a draft of before does, and words that were put in the field.
    pub(super) fn names_files(&self) -> bool {
        self.files.is_none() && self.files_failed < 3 && super::mentions::named_in(self.composer.text()).next().is_some()
    }

    /// The same of commands: they are asked for once.
    pub(super) fn asks_commands(&mut self) {
        let names = |text: &str| text.split_whitespace().any(|word| word.strip_prefix('/').is_some_and(|rest| !rest.is_empty() && !rest.contains('/')));
        if self.composer.commands.is_none() && !self.composer.asked_commands && self.conv.ready && names(self.composer.text()) {
            self.composer.asked_commands = true;
            self.ask(J::obj().with("do", "commands"));
        }
    }

    /// What was pasted is whole, wherever the caret is, and is not named on.
    pub(super) fn pasted_whole(&mut self) {
        self.composer.editor.settle();
        self.follow_menu();
    }

    /// The thing at a point of the field, in pixels.
    pub(super) fn thing_at(&self, x: f64, y: f64, scale: f64) -> Option<Piece> {
        let here = self.dock_at(x, y) == Some(Press::Field) && self.own_field().is_none() && self.note_place().is_none();
        if here { self.composer.editor.thing_at(x, y, self.dock.field, scale) } else { None }
    }

    /// Whether a press on it opens something.
    pub(super) fn opens_thing(&self, thing: &Piece) -> bool {
        match self.composer.opens(thing) {
            Some(Opens::Folder(_)) => !self.route.remote(),
            Some(Opens::Placed(words)) => match self.composer.at_place(&words) {
                Some(Which::File(n)) => self.press_of(n).is_some(),
                which => which.is_some(),
            },
            opens => opens.is_some(),
        }
    }

    /// What a press on file `n` does, at its place in the words as at its
    /// tile over them.
    fn press_of(&self, n: usize) -> Option<Press> {
        let file = self.composer.files.get(n)?;
        match () {
            () if file.failed.is_some() => Some(Press::TryFile(n)),
            () if file.pasted.is_some() => Some(Press::Filed(n)),
            () if file.picture() && !file.there => Some(Press::MarkUp(n)),
            () => Some(Press::Look(n)),
        }
    }

    /// Opens what a thing in the field is: a file or a folder as one named in
    /// the conversation, a command by the file that says what it does.
    pub(super) fn open_thing(&mut self, thing: &Piece) {
        let place = self.composer.editor.things_in(self.dock.field).into_iter().find(|(there, _)| there == thing).map_or(self.dock.field, |(_, place)| place);
        match self.composer.opens(thing) {
            Some(Opens::File(way, line)) => self.press_file(&way, line),
            Some(Opens::Folder(way)) if !self.route.remote() => {
                let whole = match way.strip_prefix("~/") {
                    Some(rest) => format!("{}/{rest}", std::env::var("HOME").unwrap_or_default().trim_end_matches('/')),
                    None if way.starts_with('/') => way,
                    None => format!("{}/{way}", self.conv.folder().trim_end_matches('/')),
                };
                self.wants.push(Want::Show(whole));
            }
            Some(Opens::Said(file)) => self.press_file(&file, 1),
            Some(Opens::Talk(talked)) => self.wants.push(Want::Talked(talked, place)),
            Some(Opens::Placed(words)) => match self.composer.at_place(&words) {
                Some(Which::Quote(n)) => self.wants.push(Want::Pick(self.terminal, self.quote_menu(n), Some(place))),
                Some(Which::File(n)) => match self.press_of(n) {
                    // Its menu stands under the place, not under the tile.
                    Some(Press::Filed(n)) => {
                        let lines = chips::file_menu(&self.composer.files[n], n);
                        self.wants.push(Want::Pick(self.terminal, lines, Some(place)));
                    }
                    Some(press) => self.dock_press(press),
                    None => {}
                },
                None => {}
            },
            Some(Opens::Key(name)) => self.wants.push(Want::Pick(self.terminal, self.key_menu(&name), Some(place))),
            Some(Opens::Folder(_)) | None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(paths: &[&str]) -> Known {
        let state = J::parse(r#"{"can":["clear"],"options":[]}"#).unwrap();
        let told = [
            r#"{"name":"/review","about":"Review a pull request","from":"agent"}"#,
            r#"{"name":"/tidy","about":"Clear what is done with","from":"you","path":"/home/ada/.claude/commands/tidy.md"}"#,
            r#"{"name":"/orbit:plan","about":"Plan an orbit","from":"plugin orbit"}"#,
        ];
        let told: Vec<Told> = told.iter().filter_map(|line| Told::of(&J::parse(line)?)).collect();
        let paths = super::super::mentions::with_folders(paths.iter().map(|path| (*path).to_owned()).collect());
        Known::anew(&Known::default(), Some(Paths::Of(Arc::new(paths))), "/w/orbit", &told, Some(&Facts { agent: "claude", state: &state }), None).unwrap()
    }

    /// Each thing in `text`: its words, and what it is called.
    fn named(known: &Known, text: &str) -> Vec<(String, String)> {
        known.pieces(text).into_iter().map(|piece| (text[piece.at].to_owned(), piece.name)).collect()
    }

    fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter().map(|(words, name)| ((*words).to_owned(), (*name).to_owned())).collect()
    }

    /// A file and a folder are told by their paths, with the lines behind
    /// them, in quotes where they have a blank, and without what ends a
    /// sentence. What is no file there stays letters, as somebody's name does,
    /// and nothing is one in code.
    #[test]
    fn a_file_that_is_there_is_told_wherever_it_stands_in_the_words() {
        let known = known(&["README.md", "src/app/feed.rs", "src/app/talk/feed.rs", "my notes.md", "docs/a(1).md"]);
        let told = named(&known, "See @README.md, (@src/app/) and @\"my notes.md\": ada@README.md, @ada, @src/ap/feed.rs, @docs/a(1).md.");
        assert_eq!(told, pairs(&[("@README.md", "README.md"), ("@src/app/", "app/"), ("@\"my notes.md\"", "my notes.md"), ("@docs/a(1).md", "a(1).md")]));
        let told = named(&known, "@src/app/feed.rs:12-30, @./README.md#L4 and @/w/orbit/README.md:7:2 or @src/app");
        assert_eq!(told, pairs(&[("@src/app/feed.rs:12-30", "feed.rs:12-30"), ("@./README.md#L4", "README.md#L4"), ("@/w/orbit/README.md:7:2", "README.md:7:2"), ("@src/app", "app")]));
        // Two of one name say in which folder each is.
        let told = named(&known, "@src/app/feed.rs as @src/app/talk/feed.rs:3 and @src/app/feed.rs");
        assert_eq!(told, pairs(&[("@src/app/feed.rs", "app/feed.rs"), ("@src/app/talk/feed.rs:3", "talk/feed.rs:3"), ("@src/app/feed.rs", "app/feed.rs")]));
        let told = named(&known, "`@README.md` ``a ` @README.md`` @README.md ` @README.md\n```\n@README.md\n```\n@README.md");
        assert_eq!(told, pairs(&[("@README.md", "README.md"), ("@README.md", "README.md"), ("@README.md", "README.md")]));
        assert_eq!(known.pieces("Look at @src/app/feed.rs:12")[0].whole, "src/app/feed.rs:12");
        assert_eq!(known.opens("@src/app/feed.rs:12-30"), Some(Opens::File("src/app/feed.rs".into(), 12)));
        assert_eq!(known.opens("@/w/orbit/README.md#L4"), Some(Opens::File("README.md".into(), 4)));
        assert_eq!(known.opens("@src/app"), Some(Opens::Folder("src/app".into())));
        assert!(named(&Known::default(), "@README.md").is_empty());
    }

    /// Every command is one at the beginning of a message, and within it
    /// what the agent can be told of there. A path is none.
    #[test]
    fn a_command_is_told_at_the_beginning_and_a_skill_everywhere() {
        let known = known(&[]);
        assert_eq!(named(&known, "/review the change, then /review and /tidy. Then /orbit:plan!"), pairs(&[("/review", "/review"), ("/tidy", "/tidy"), ("/orbit:plan", "/orbit:plan")]));
        assert_eq!(named(&known, "/clear"), pairs(&[("/clear", "/clear")]));
        assert!(named(&known, "/tidy/up and a/tidy or /tidying, /unknown").is_empty());
        assert_eq!(known.opens("/tidy"), Some(Opens::Said("/home/ada/.claude/commands/tidy.md".into())));
        assert_eq!(known.opens("/review"), None);
        assert_eq!(known.pieces("/tidy up")[0].whole, "Clear what is done with");
    }

    /// A conversation is one thing from its first quote to the bracket that
    /// ends it, wherever it is, and says the same again when it is written.
    #[test]
    fn a_conversation_is_told_as_every_client_writes_it() {
        let here = "“Mend the parser” (moonship chat read claude:3f2a9c1e-7a10-4b8e-9b0e-0c5a4d1f2e33)";
        let there = "“Tidy up the feed” (moonship --on workbench chat read codex:0199aa)";
        let text = format!("“Said so”, as in {here} and {there}.");
        let known = Known::default();
        assert_eq!(named(&known, &text), pairs(&[(here, "Mend the parser"), (there, "Tidy up the feed")]));
        let told = known.pieces(&text);
        assert_eq!((told[0].sort, told[1].sort), (Sort::Talk(Icon::Claude), Sort::Talk(Icon::Codex)));
        assert_eq!(told[1].whole, "Open this conversation with Codex on workbench");
        for words in [here, there] {
            assert_eq!(Talked::read(words).unwrap().words(), words);
        }
        let blanks = Talked { name: "Say “no”\n twice".into(), on: Some("my box".into()), agent: "pi".into(), session: "a1".into() };
        assert_eq!(blanks.words(), "“Say \"no\" twice” (moonship --on 'my box' chat read pi:a1)");
        assert_eq!(Talked::read(&blanks.words()).unwrap().on.as_deref(), Some("my box"));
        // A name as long as the message it was made of is cut.
        let long = Talked { name: "word ".repeat(40), ..blanks };
        assert_eq!(long.words().split_once('”').unwrap().0.chars().count(), 1 + 79 + 1);
        assert!(named(&known, "“Mend” (moonship chat read claude) “Mend” (moonship chat send claude:1 “Mend” (see claude:1)").is_empty());
        // Pasted for its own computer it is one of there.
        let both = format!("As {there} and {here}, on “workbench” (moonship --on workbench).");
        assert_eq!(Talked::told_on(&both, "workbench").unwrap(), both.replacen("--on workbench ", "", 1));
        assert!(Talked::told_on(&both, "studio").is_none() && Talked::told_on(here, "local").is_none());
    }

    /// A computer and an agent are told by the command that reaches them.
    #[test]
    fn a_computer_and_an_agent_are_told_by_how_they_are_reached() {
        let known = Known::default();
        let text = "Try it on “workbench” (moonship --on workbench), “my box” (moonship --on 'my box') and with “Codex · Work” (moonship ask codex@work).";
        let told = known.pieces(text);
        assert_eq!(told.iter().map(|piece| (piece.sort, piece.name.as_str())).collect::<Vec<_>>(), [(Sort::Computer, "workbench"), (Sort::Computer, "my box"), (Sort::Agent(Icon::Codex), "Codex · Work")]);
        assert!(named(&known, "“a” (moonship close 3) “b” (moonship --on x close 3) “c” (moonship ask) “d” (moonship --on )").is_empty());
        assert_eq!(known.opens("“workbench” (moonship --on workbench)"), None);
    }

    /// It is told anew only where something of it changed.
    #[test]
    fn what_is_known_is_told_anew_only_where_it_changed() {
        let paths = Paths::Of(Arc::new(vec!["a.rs".to_owned()]));
        let first = Known::anew(&Known::default(), Some(paths.clone()), "/w", &[], None, None).unwrap();
        assert!(Known::anew(&first, Some(paths.clone()), "/w", &[], None, None).is_none());
        assert!(Known::anew(&first, Some(Paths::Of(Arc::new(vec!["a.rs".to_owned()]))), "/w", &[], None, None).is_some());
        assert!(Known::anew(&first, None, "/w", &[], None, None).is_some());
        assert!(Known::anew(&first, Some(paths), "/w", &[], None, Some(&Elsewhere::new(&desktop::window::Waker::default()))).is_some());
    }

    /// A folder and a file elsewhere on this computer are told once they
    /// were found there, with the lines of a file; where the words are for
    /// another computer they stay letters.
    #[test]
    fn what_lies_elsewhere_on_this_computer_is_told_once_it_was_found() {
        let folder = std::env::temp_dir().join(format!("moonship-pills-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("my parts")).unwrap();
        std::fs::write(folder.join("feed.rs"), "One").unwrap();
        let place = folder.display().to_string();
        let text = format!("Like @\"{place}/my parts\" and @{place}/feed.rs:12, not @{place}/gone.rs");
        let elsewhere = Elsewhere::new(&desktop::window::Waker::default());
        let anew = |before: &Known| Known::anew(before, None, "/w/orbit", &[], None, Some(&elsewhere));
        let first = anew(&Known::default()).unwrap();
        // Nothing was looked for yet; it is as the words are read.
        assert!(anew(&first).is_none() && named(&first, &text).is_empty());
        assert!(crate::patience::comes(|| elsewhere.found() == 2));
        let then = anew(&first).unwrap();
        assert_eq!(named(&then, &text), pairs(&[(&format!("@\"{place}/my parts\""), "my parts"), (&format!("@{place}/feed.rs:12"), "feed.rs:12")]));
        assert_eq!(then.opens(&format!("@\"{place}/my parts\"")), Some(Opens::Folder(format!("{place}/my parts"))));
        assert_eq!(then.opens(&format!("@{place}/feed.rs:12")), Some(Opens::File(format!("{place}/feed.rs"), 12)));
        assert!(named(&Known::default(), &text).is_empty());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
