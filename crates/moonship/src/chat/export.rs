//! A conversation as one file that a person keeps, sends or reads elsewhere
//! (0.52): Markdown, or a page that any browser shows, made of all that was
//! written down of it until then. What was done is folded under what was said,
//! as a chat shows it. Whose computer it was stays out of it: a home is `~`, and
//! a key that was typed or printed is hidden.

use super::asked::Later;
use super::js::J;
use super::whole::Whole;
use super::{brief, ran, several, show, talk, visuals};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

mod page;

/// How long it may take to be made: one that goes on in a Terminal may have to
/// be read there from its beginning first.
const LONG: Duration = Duration::from_secs(90);
/// How much of it goes at once: the conversation goes on between.
const PART: usize = super::pictures::PART;
/// How long one is kept for whoever asks for the rest of it, and how many are.
const HELD: Duration = Duration::from_secs(60);
const MOST_HELD: usize = 2;
/// The most of what one step printed: its end, which tells how it went.
const PRINTED: usize = 4 << 10;
/// How many of the files a turn changed are named.
const NAMED: usize = 3;

const GONE: &str = "That took too long. Export it again.";
const HIDDEN: &str = "[hidden]";

/// What it is made as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum As {
    Markdown,
    Page,
}

impl As {
    pub fn named(word: &str) -> Option<As> {
        match word {
            "markdown" => Some(As::Markdown),
            "page" => Some(As::Page),
            _ => None,
        }
    }

    /// The one a file of this name is.
    pub fn of_file(name: &str) -> Option<As> {
        match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
            "md" | "markdown" => Some(As::Markdown),
            "html" | "htm" => Some(As::Page),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            As::Markdown => "markdown",
            As::Page => "page",
        }
    }

    fn kind(self) -> &'static str {
        match self {
            As::Markdown => "text/markdown",
            As::Page => "text/html",
        }
    }

    fn ending(self) -> &'static str {
        match self {
            As::Markdown => "md",
            As::Page => "html",
        }
    }
}

/// The file made of `whole`: its name and all that is in it. Its `thoughts` are
/// among it only where they were asked for.
pub fn made(whole: &Whole, of: As, thoughts: bool) -> Result<(String, String), String> {
    let told = Told::new(whole, thoughts);
    if !told.parts.iter().any(|part| matches!(part, Part::Said(item) if item.str("kind") != Some("note"))) {
        return Err("Nothing was said in it yet.".into());
    }
    let words = match of {
        As::Markdown => markdown(&told),
        As::Page => page::page(&told),
    };
    Ok((format!("{}.{}", file_name(&told.title), of.ending()), words))
}

/// One that goes in parts, for as long as they are asked for.
#[derive(Clone)]
struct Made {
    /// What a client knows it by.
    stamp: String,
    of: As,
    name: String,
    bytes: Arc<[u8]>,
    until: Instant,
}

static GOING: Mutex<Vec<Made>> = Mutex::new(Vec::new());

/// Answers `{"do":"export"}` with `key`: its first part later, once it is made
/// of what `whole` reads, the others at once.
pub fn ask(later: &mut Later, key: &str, request: &J, whole: impl FnOnce() -> Result<Whole, String> + Send + 'static) -> Option<Result<J, String>> {
    let Some(of) = As::named(request.str("as").unwrap_or("page")) else {
        return Some(Err("A conversation goes into a file as markdown or as a page.".into()));
    };
    if let Some(from) = request.num("from").filter(|from| *from >= 1.0) {
        return Some(rest(of, request.str("stamp"), from as usize).ok_or_else(|| GONE.to_owned()));
    }
    let thoughts = request.flag("thoughts");
    later.long("export", key, LONG, move || {
        let (name, words) = made(&whole()?, of, thoughts)?;
        let made = Made { stamp: super::journal::new_id()?, of, name, bytes: words.into_bytes().into(), until: Instant::now() + HELD };
        let first = made.part(0);
        if made.bytes.len() > PART {
            hold(made);
        }
        Ok(first)
    });
    None
}

/// The part from `from` on of the one with this `stamp`, or of the last that was
/// made as `of`.
fn rest(of: As, stamp: Option<&str>, from: usize) -> Option<J> {
    let mut going = GOING.lock().unwrap_or_else(PoisonError::into_inner);
    let made = going.iter_mut().rev().find(|made| stamp.map_or(made.of == of, |stamp| made.stamp == stamp))?;
    made.until = Instant::now() + HELD;
    Some(made.part(from))
}

impl Made {
    fn part(&self, from: usize) -> J {
        let from = from.min(self.bytes.len());
        let part = &self.bytes[from..self.bytes.len().min(from + PART)];
        J::obj()
            .with("name", self.name.as_str())
            .with("type", self.of.kind())
            .with("bytes", self.bytes.len())
            .with("stamp", self.stamp.as_str())
            .with("from", from)
            .with("data", crate::resume::encoded(part))
    }
}

/// Keeps `made` for whoever asks for the rest of it, for a while.
fn hold(made: Made) {
    let going = || GOING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut held = going();
    if held.len() >= MOST_HELD {
        held.remove(0);
    }
    held.push(made);
    drop(held);
    let _ = std::thread::Builder::new().name("chat-export".into()).spawn(move || {
        loop {
            let next = {
                let mut held = going();
                let now = Instant::now();
                held.retain(|made| made.until > now);
                held.iter().map(|made| made.until).min()
            };
            let Some(next) = next else { return };
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    });
}

/// What the file of a conversation called `title` is called, wherever it goes.
fn file_name(title: &str) -> String {
    let plain: String = title.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { ' ' } else { c }).collect();
    let words = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = words.trim_matches(['.', ' ']).chars().take(80).collect();
    if name.trim().is_empty() { "Conversation".to_owned() } else { name.trim_end().to_owned() }
}

/// Writes `bytes` into `folder` as a new file called `name`, or as the next of
/// that name where one is there already ("Mend the parser 2.html"): which it was.
pub fn place(folder: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    // It is of another computer's making, maybe: a name and nothing more.
    let name = crate::uploads::clean_name(name).ok_or("The file has no name.")?;
    let (stem, ending) = name.rsplit_once('.').unwrap_or((&name, "txt"));
    for n in 1..1000 {
        let path = folder.join(if n == 1 { format!("{stem}.{ending}") } else { format!("{stem} {n}.{ending}") });
        let failed = |e: std::io::Error| format!("{} could not be written ({e}).", path.display());
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                // A part of it would be taken for the whole.
                let written = file.write_all(bytes).and_then(|()| crate::restore::flushed(file.sync_all()));
                return written.inspect_err(|_| drop(std::fs::remove_file(&path))).map_err(failed).map(|()| path.clone());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(e)),
        }
    }
    Err(format!("There are too many files called {name} here."))
}

/// A stretch of a conversation, as the file shows it.
enum Part<'a> {
    /// In sight: a message, an answer, a question with what was said to it, a
    /// note.
    Said(&'a J),
    /// Folded: what was done between two of those, with its turn where this is
    /// the first of that.
    Done(Vec<&'a J>, Option<&'a J>),
    /// What a turn came to, under its last.
    Ended(&'a J),
}

/// The conversation as it is told.
struct Told<'a> {
    whole: &'a Whole,
    title: String,
    home: String,
    parts: Vec<Part<'a>>,
    /// What each sub-agent said and did, by the step that began it.
    inside: HashMap<&'a str, Vec<&'a J>>,
    thoughts: bool,
}

impl<'a> Told<'a> {
    fn new(whole: &'a Whole, thoughts: bool) -> Told<'a> {
        let home = std::env::var("HOME").ok().filter(|home| home.starts_with('/') && home.len() > 1).unwrap_or_default();
        let home = home.trim_end_matches('/').to_owned();
        let mut inside: HashMap<&str, Vec<&J>> = HashMap::new();
        for item in &whole.items {
            if let Some(step) = item.str("in") {
                inside.entry(step).or_default().push(item);
            }
        }
        let title = shared(&whole.called().unwrap_or_else(|| "A conversation".to_owned()), &home);
        Told { whole, title, parts: parts(&whole.items, thoughts), inside, thoughts, home }
    }

    /// Words of the conversation as they may leave this computer.
    fn plain(&self, text: &str) -> String {
        shared(text, &self.home)
    }

    /// An answer's words: a page it shows is named.
    fn answer(&self, item: &J) -> String {
        self.plain(&visuals::line::told(item.str("text").unwrap_or_default()))
    }

    fn agent(&self) -> &str {
        Some(self.whole.says("name")).filter(|name| !name.is_empty()).unwrap_or("The agent")
    }

    /// Who wrote a message: a person, or what of Moonship or of a Terminal did.
    fn writer(&self, item: &J) -> String {
        talk::sender(item).map_or_else(|| "You".to_owned(), |by| self.plain(&by))
    }

    /// The agent, the folder it works in, and from when to when.
    fn about(&self) -> String {
        let when: Vec<f64> = self.whole.items.iter().filter_map(|item| item.num("when")).collect();
        let day = |at: Option<&f64>| at.and_then(|at| moment(*at)).map(|(day, _)| day);
        let days = match (day(when.first()), day(when.last())) {
            (Some(first), Some(last)) if first != last => Some(format!("{first} to {last}")),
            (first, last) => first.or(last),
        };
        let folder = Some(self.plain(self.whole.says("folder"))).filter(|folder| !folder.is_empty());
        std::iter::once(self.agent().to_owned()).chain(folder).chain(days).collect::<Vec<_>>().join(" · ")
    }

    /// A step in a line: what it was for in the agent's own words, else what it
    /// did, and how that went.
    fn step(&self, step: &J) -> String {
        let about = step.str("about").map(str::trim).filter(|about| !about.is_empty());
        self.plain(&about.map_or_else(|| brief::step(step), |about| format!("{about}{}", brief::facts(step))))
    }

    /// What a step printed: the end of it where it is long, and how much of it
    /// is left out.
    fn printed(&self, step: &J) -> Option<(String, usize)> {
        let out = super::printed::words(step.str("out")?);
        let out = out.trim_end();
        let mut from = out.len().saturating_sub(PRINTED);
        while !out.is_char_boundary(from) {
            from += 1;
        }
        // From the beginning of a line on.
        if from > 0 {
            from = out[from..].find('\n').map_or(from, |end| from + end + 1);
        }
        let left = from + step.num("cut").filter(|cut| *cut > 0.0).map_or(0, |cut| cut as usize);
        let end = self.plain(&out[from..]);
        (!end.trim().is_empty()).then_some((end, left))
    }

    /// The words of what is folded: for how long its turn worked, and how many
    /// steps are in it.
    fn folded(items: &[&J], turn: Option<&J>) -> String {
        let count = |of: &str| items.iter().filter(|item| item.str("kind") == Some(of)).count() as u64;
        let took = turn.and_then(|turn| turn.num("ms")).map(|ms| format!("Worked for {}", show::took(ms)));
        let steps = Some(count("step")).filter(|steps| *steps > 0).map(|steps| ran::many(steps, "step"));
        let all: Vec<String> = took.into_iter().chain(steps).collect();
        if all.is_empty() { "Said on the way".to_owned() } else { all.join(" · ") }
    }

    /// What a turn came to in a line: how it ended, where it is not simply
    /// done, what it changed, and how its tests did.
    fn came_to(&self, turn: &J) -> Option<String> {
        let ended = match (turn.str("end"), turn.str("by")) {
            (Some("stopped"), Some("message")) => None,
            (Some("stopped"), _) => Some("Stopped".to_owned()),
            (Some("failed"), Some("plan")) => Some("Plan ran out".to_owned()),
            (Some("failed"), _) => Some("Failed".to_owned()),
            _ => None,
        };
        let [files, add, del] = several::sums(turn);
        let changed = files.filter(|files| *files > 0).map(|files| {
            let named = several::files_named(turn);
            let named = if named.len() as u64 == files && named.len() <= NAMED { named.join(", ") } else { ran::many(files, "file") };
            format!("Changed {named}{}", add.zip(del).map(|(add, del)| format!(" (+{add} −{del})")).unwrap_or_default())
        });
        let ran = turn.get("ran").filter(|ran| !matches!(ran.str("line"), Some("commands" | "pictures" | "answers"))).and_then(ran::words);
        let all: Vec<String> = ended.into_iter().chain(changed).chain(ran).collect();
        (!all.is_empty()).then(|| self.plain(&all.join(" · ")))
    }

    /// The names of the files of a message or an answer.
    fn files(&self, item: &J) -> Vec<String> {
        item.arr("files").iter().filter_map(|file| file.str("name")).map(|name| self.plain(name)).collect()
    }
}

/// What is in sight and what is folded of `items`, in their order. What a
/// sub-agent said and did is with its step.
fn parts(items: &[J], thoughts: bool) -> Vec<Part<'_>> {
    let own: Vec<&J> = items.iter().filter(|item| item.get("in").is_none()).collect();
    let turns: HashMap<&str, &J> = own.iter().filter(|item| item.str("kind") == Some("turn")).filter_map(|turn| Some((turn.str("id")?, *turn))).collect();
    let keeps: HashSet<&str> = turns.values().flat_map(|turn| turn.arr("keeps")).filter_map(J::as_str).collect();
    let turn_of = |item: &J| item.str("turn").or_else(|| item.str("id").filter(|_| item.str("kind") == Some("turn"))).map(str::to_owned);
    // Where each turn ends.
    let mut last: HashMap<String, usize> = HashMap::new();
    for (at, item) in own.iter().enumerate() {
        if let Some(turn) = turn_of(item) {
            last.insert(turn, at);
        }
    }
    let mut all = Vec::new();
    let (mut fold, mut begun): (Vec<&J>, Option<&J>) = (Vec::new(), None);
    for (at, item) in own.iter().copied().enumerate() {
        let turn = turn_of(item);
        // Which of its words stay in sight a turn says once it ended; one that
        // does not, of an older chat, keeps them all.
        let stays = |item: &J| turn.as_deref().and_then(|turn| turns.get(turn)).is_none_or(|turn| turn.get("keeps").is_none()) || item.str("id").is_some_and(|id| keeps.contains(id));
        let says = item.str("text").is_some_and(|text| !text.trim().is_empty());
        let seen = match item.str("kind").unwrap_or_default() {
            "turn" => {
                begun = Some(item);
                None
            }
            // What waits was not said yet.
            "user" => (item.str("state") != Some("waiting") && (says || !item.arr("files").is_empty())).then_some(true),
            "text" => says.then(|| stays(item)),
            "thought" => (thoughts && says).then_some(false),
            // A line that the person ran by themselves.
            "step" => Some(turn.is_none()),
            "ask" => (item.str("state") == Some("answered")).then(|| !brief::decided(item).is_empty()),
            "note" => says.then(|| turn.is_none() || item.str("tone") != Some("plain")),
            "plan" => Some(false),
            _ => None,
        };
        match seen {
            Some(true) => {
                if !fold.is_empty() {
                    all.push(Part::Done(std::mem::take(&mut fold), begun.take()));
                }
                all.push(Part::Said(item));
            }
            Some(false) => fold.push(item),
            None => {}
        }
        let ends = turn.filter(|turn| last.get(turn) == Some(&at)).and_then(|turn| turns.get(turn.as_str()).copied());
        if let Some(turn) = ends {
            if !fold.is_empty() {
                all.push(Part::Done(std::mem::take(&mut fold), begun.take()));
            }
            begun = None;
            all.push(Part::Ended(turn));
        }
    }
    if !fold.is_empty() {
        all.push(Part::Done(fold, begun));
    }
    all
}

/// The day and the time of `ms`, since 1970, by this computer's clock: "27
/// December 2026" and "14:05".
fn moment(ms: f64) -> Option<(String, String)> {
    let at = (ms.is_finite() && ms >= 1000.0).then_some((ms / 1000.0) as u64)?;
    let local = i64::try_from(at).ok()? + crate::sys::utc_offset(at);
    let (year, month, day) = crate::crash::civil(u64::try_from(local.div_euclid(86_400)).ok()?);
    let minutes = local.rem_euclid(86_400) / 60;
    let month = crate::tasks::schedule::MONTHS[(month as usize).clamp(1, 12) - 1];
    Some((format!("{day} {month} {year}"), format!("{:02}:{:02}", minutes / 60, minutes % 60)))
}

/// The time over what is said next, with its day where that is another than
/// before.
#[derive(Default)]
struct Clock {
    day: String,
}

impl Clock {
    fn at(&mut self, item: &J) -> Option<String> {
        let (day, time) = moment(item.num("when")?)?;
        let same = std::mem::replace(&mut self.day, day.clone()) == day;
        Some(if same { time } else { format!("{day}, {time}") })
    }
}

/// `text` as it may leave this computer.
fn shared(text: &str, home: &str) -> String {
    keyless(&if home.is_empty() { text.to_owned() } else { homely(text, home) })
}

/// `text` with `~` for the home that a path in it begins with: it has the name
/// of whoever's computer it is.
fn homely(text: &str, home: &str) -> String {
    let of_a_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-');
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, _) in text.match_indices(home) {
        let (before, after) = (&text[..at], &text[at + home.len()..]);
        // Not a folder of another disk, nor one whose name goes on.
        let begins = before.ends_with("//") || !before.ends_with(|c: char| of_a_name(c) || matches!(c, '/' | '.'));
        if begins && !after.starts_with(of_a_name) {
            out.push_str(&text[from..at]);
            out.push('~');
            from = at + home.len();
        }
    }
    out.push_str(&text[from..]);
    out
}

/// How the keys of services begin, which say by it what they are.
const KEYS: [&str; 17] = ["sk-", "ghp_", "gho_", "ghs_", "ghu_", "ghr_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "xapp-", "gsk_", "xai-", "AIza", "AKIA", "npm_", "hf_"];
/// How the lines of a private key are named, before it and after it.
const BLOCK: &str = "PRIVATE KEY-----";

/// `text` without a key that says by its beginning that it is one. A word that
/// only stands beside one is left: in code it is no secret (`let token = …`).
fn keyless(text: &str) -> String {
    let mut text = text.to_owned();
    if text.contains(BLOCK) {
        let (mut out, mut rest) = (String::new(), text.as_str());
        while let Some(named) = rest.find(BLOCK).map(|at| at + BLOCK.len()) {
            let (before, after) = rest.split_at(named);
            let key = private(after);
            out.push_str(before);
            if !key.is_empty() {
                out.push_str(&after[..key.start]);
                out.push_str(HIDDEN);
            }
            rest = &after[key.end..];
        }
        out.push_str(rest);
        text = out;
    }
    if !KEYS.iter().any(|key| text.contains(key)) {
        return text;
    }
    let of_a_key = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    text.split_inclusive(|c: char| !of_a_key(c))
        .flat_map(|piece| {
            let word = piece.trim_end_matches(|c: char| !of_a_key(c));
            let secret = KEYS.iter().any(|key| word.strip_prefix(key).is_some_and(|rest| rest.len() >= 16 && rest.bytes().any(|b| b.is_ascii_digit())));
            [if secret { HIDDEN } else { word }, &piece[word.len()..]]
        })
        .collect()
}

/// Where in `after`, which stands behind the line that names a private key, that
/// key is: on the same line up to what ends it, or as the rows of letters and
/// digits under it. Nowhere where one is only spoken of.
fn private(after: &str) -> Range<usize> {
    let line = after.find('\n').unwrap_or(after.len());
    if let Some(end) = after[..line].find("-----END ") {
        return 0..end;
    }
    let row = |text: &str, least: usize| {
        let text = text.trim().trim_start_matches(['+', '-', ' ']);
        text.len() >= least && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    };
    let from = (line + 1).min(after.len());
    let mut to = from;
    while to < after.len() {
        let end = after[to..].find('\n').map_or(after.len(), |end| to + end);
        if !row(&after[to..end], if to == from { 16 } else { 1 }) {
            break;
        }
        to = (end + 1).min(after.len());
    }
    // The end of its last row stays.
    if to == from { 0..0 } else { from..to - usize::from(after[..to].ends_with('\n')) }
}

/// The conversation as Markdown: heads over who spoke, and what was done in
/// parts that fold wherever Markdown is shown.
fn markdown(told: &Told) -> String {
    let mut out = format!("# {}\n\n{}\n", told.title, told.about());
    let mut clock = Clock::default();
    // Whether the agent's head stands over what comes.
    let mut speaks = false;
    for part in &told.parts {
        let of_the_agent = match part {
            Part::Said(item) => matches!(item.str("kind"), Some("text" | "ask")),
            Part::Done(..) => true,
            Part::Ended(_) => false,
        };
        if of_the_agent && !speaks {
            let first = match part {
                Part::Said(item) => Some(*item),
                Part::Done(items, _) => items.first().copied(),
                Part::Ended(_) => None,
            };
            let when = first.and_then(|item| clock.at(item)).map(|when| format!(" · {when}")).unwrap_or_default();
            out.push_str(&format!("\n## {}{when}\n", told.agent()));
            speaks = true;
        }
        match part {
            Part::Said(item) => match item.str("kind").unwrap_or_default() {
                "user" => {
                    let when = clock.at(item).map(|when| format!(" · {when}")).unwrap_or_default();
                    out.push_str(&format!("\n## {}{when}\n\n{}\n", told.writer(item), told.plain(item.str("text").unwrap_or_default()).trim()));
                    let files = told.files(item);
                    if !files.is_empty() {
                        out.push_str(&format!("\nAttached: {}\n", files.join(", ")));
                    }
                    if item.str("state") == Some("failed") {
                        out.push_str("\n*Not sent.*\n");
                    }
                    speaks = false;
                }
                "text" => out.push_str(&format!("\n{}\n", told.answer(item).trim())),
                "ask" => out.push_str(&format!("\nAsked and answered:\n\n{}\n", told.plain(&brief::decided(item).join("\n")))),
                "step" => out.push_str(&format!("\n{}\n", step(told, item, 0).trim_end())),
                _ => out.push_str(&format!("\n*{}*\n", told.plain(item.str("text").unwrap_or_default()).trim())),
            },
            Part::Done(items, turn) => {
                let inside: String = items.iter().map(|item| done(told, item, 0)).collect();
                out.push_str(&format!("\n<details>\n<summary>{}</summary>\n\n{}\n\n</details>\n", Told::folded(items, *turn), inside.trim_end()));
            }
            Part::Ended(turn) => {
                if let Some(came) = told.came_to(turn) {
                    out.push_str(&format!("\n*{came}*\n"));
                }
            }
        }
    }
    out
}

/// How deep the sub-agents of sub-agents are told.
const DEEP: usize = 4;

/// One thing of what is folded, as an entry of a list.
fn done(told: &Told, item: &J, depth: usize) -> String {
    let pad = "  ".repeat(depth);
    let words = |text: &str| told.plain(text).trim().replace('\n', &format!("\n{pad}  "));
    match item.str("kind").unwrap_or_default() {
        "step" => step(told, item, depth),
        "text" => format!("{pad}- {}\n", told.answer(item).trim().replace('\n', &format!("\n{pad}  "))),
        "thought" if told.thoughts => format!("{pad}- *Thought:* {}\n", words(item.str("text").unwrap_or_default())),
        "plan" => item.arr("steps").iter().filter_map(|step| Some((step.str("text")?, step.str("state") == Some("done")))).map(|(text, done)| format!("{pad}- [{}] {}\n", if done { 'x' } else { ' ' }, words(text))).collect(),
        "ask" => format!("{pad}- {}\n", words(&show::asked(item))),
        "note" | "user" => format!("{pad}- {}\n", words(item.str("text").unwrap_or_default())),
        _ => String::new(),
    }
}

/// A step with what a command printed or a change changed, and what a sub-agent
/// did in it.
fn step(told: &Told, item: &J, depth: usize) -> String {
    let pad = "  ".repeat(depth);
    let mut out = format!("{pad}- {}\n", told.step(item).split_whitespace().collect::<Vec<_>>().join(" "));
    // More ticks than what is between them has in a row.
    let block = |lang: &str, text: &str| {
        let ticks = "`".repeat(3_usize.max(text.split(|c: char| c != '`').map(str::len).max().unwrap_or(0) + 1));
        format!("\n{ticks}{lang}\n{}\n{ticks}\n\n", text.trim_end()).lines().map(|line| if line.is_empty() { "\n".to_owned() } else { format!("{pad}  {line}\n") }).collect::<String>()
    };
    if item.str("verb") == Some("run") && item.str("about").is_some() {
        out.push_str(&block("sh", &told.plain(item.str("what").unwrap_or_default())));
    }
    if let Some(diff) = item.str("diff").filter(|diff| !diff.trim().is_empty()) {
        out.push_str(&block("diff", &told.plain(diff)));
    }
    let inside = item.str("id").and_then(|id| told.inside.get(id)).filter(|_| depth < DEEP);
    if let Some((printed, _)) = told.printed(item).filter(|_| inside.is_none() || item.str("verb") != Some("agent")) {
        out.push_str(&block("", &printed));
    }
    for item in inside.into_iter().flatten() {
        out.push_str(&done(told, item, depth + 1));
    }
    out
}

#[cfg(test)]
mod tests;
