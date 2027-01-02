//! The notifications one can find again: what an agent finished, asked or
//! failed at, a check that failed, a pull request merged, a scheduled task
//! that ran. The Core of the computer they are of keeps them, newest last,
//! so that every window and phone shows the same list with the same unread
//! ones, and after a restart too.
//!
//! The Core rings nothing: each window rings what is new as its settings
//! say. Another part posts one with [`request`] from anywhere, or with
//! `Core::notify` inside the Core.

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use crate::restore::{Owner, Says, says};
use crate::wire::{Reader, Writer};

/// What a notification is of. A kind has its own switches in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// An agent finished its turn.
    Done,
    /// An agent asks something: an answer or an approval.
    Asks,
    /// An agent stopped with an error.
    Failed,
    /// A check of a pull request failed, or a pull request was merged.
    Checks,
    /// A scheduled task ran.
    Tasks,
    /// An agent's plan stopped its turn: the conversation waits for its
    /// plan, and is no failure (0.29).
    Limit,
    /// A limit that was used up started anew (0.31).
    Renewed,
    /// A banked reset is about to end unused (0.31).
    Resets,
}

impl Kind {
    pub const ALL: [Kind; 8] = [Kind::Done, Kind::Asks, Kind::Failed, Kind::Checks, Kind::Tasks, Kind::Limit, Kind::Renewed, Kind::Resets];

    pub fn word(self) -> &'static str {
        match self {
            Kind::Done => "done",
            Kind::Asks => "asks",
            Kind::Failed => "failed",
            Kind::Checks => "checks",
            Kind::Tasks => "tasks",
            Kind::Limit => "limit",
            Kind::Renewed => "renewed",
            Kind::Resets => "resets",
        }
    }

    pub fn named(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.word() == word)
    }
}

/// The kinds every window and phone knows: those before 0.31. One that
/// does not say which it knows is told of these alone, and counts these
/// alone, so that its count and its list agree.
pub const FIRST_KINDS: [Kind; 6] = [Kind::Done, Kind::Asks, Kind::Failed, Kind::Checks, Kind::Tasks, Kind::Limit];

/// The word before the kinds a client knows, in a request of the list
/// (0.31): `notifications [MOST] kinds done,asks,…` and `read all kinds
/// done,asks,…`. The next new kind needs no other word: a client of then
/// names it too.
pub const KINDS: &str = "kinds";

/// The words a window of this version adds to its requests of the list:
/// every kind it knows.
pub fn kinds_words() -> [String; 2] {
    [KINDS.to_owned(), Kind::ALL.iter().map(|kind| kind.word()).collect::<Vec<_>>().join(",")]
}

/// Which kinds a client knows, as its request said them: none said, the
/// first kinds alone.
pub fn known(said: Option<&str>) -> Vec<Kind> {
    match said {
        Some(words) => words.split(',').filter_map(Kind::named).collect(),
        None => FIRST_KINDS.to_vec(),
    }
}

/// A notification to post: what it says, and where a press on it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct New {
    pub kind: Kind,
    /// One short line: `Claude finished`, `Checks failed on #42`.
    pub title: String,
    /// What it says below that, if anything.
    pub body: String,
    /// The workspace it is of, by its id in the projects' catalog: empty
    /// for none.
    pub workspace: String,
    /// The Terminal a press opens, or 0 for the workspace as it was left.
    pub terminal: u32,
    /// A web address a press opens instead, such as a pull request's.
    pub link: String,
    /// What makes two the same: a newer one with the key takes the older's
    /// place. Empty for none.
    pub key: String,
}

impl New {
    #[allow(clippy::self_named_constructors)]
    pub fn new(kind: Kind, title: impl Into<String>) -> New {
        New { kind, title: title.into(), body: String::new(), workspace: String::new(), terminal: 0, link: String::new(), key: String::new() }
    }
    pub fn body(mut self, body: impl Into<String>) -> New {
        self.body = body.into();
        self
    }
    pub fn workspace(mut self, workspace: impl Into<String>) -> New {
        self.workspace = workspace.into();
        self
    }
    pub fn terminal(mut self, terminal: u32) -> New {
        self.terminal = terminal;
        self
    }
    pub fn link(mut self, link: impl Into<String>) -> New {
        self.link = link.into();
        self
    }
    pub fn key(mut self, key: impl Into<String>) -> New {
        self.key = key.into();
        self
    }

    /// As `Request::List` carries it: `notify KIND TITLE BODY WORKSPACE
    /// TERMINAL LINK KEY`, each part clipped as the Core keeps it, so that
    /// the request stays under what the Core takes.
    pub fn words(&self) -> Vec<String> {
        let words = ["notify", self.kind.word(), &clip(&self.title, TITLE), &clip(&self.body, BODY), &self.workspace, &self.terminal.to_string(), &clip(&self.link, LINK), &clip(&self.key, TITLE)];
        words.map(str::to_owned).to_vec()
    }

    /// What `words` said, after `notify`: anything past what this version
    /// knows is left out. A workspace is kept only by its id in the
    /// projects' catalog, and every part only so far, in bytes.
    pub fn from_words(words: &[String]) -> Option<New> {
        let get = |at: usize| words.get(at).map(String::as_str).unwrap_or_default();
        let workspace = match crate::rows::Row::parse(get(3)) {
            Some(crate::rows::Row::Workspace(id)) => id,
            _ => String::new(),
        };
        let new = New {
            kind: Kind::named(words.first()?)?,
            title: clip(get(1), TITLE),
            body: clip(get(2), BODY),
            workspace,
            terminal: get(4).parse().unwrap_or(0),
            // Only a page on the web, whole: a press opens nothing else.
            link: Some(clip(get(5), LINK)).filter(|link| (link.starts_with("https://") || link.starts_with("http://")) && !link.contains(char::is_whitespace)).unwrap_or_default(),
            key: clip(get(6), TITLE),
        };
        (!new.title.trim().is_empty()).then_some(new)
    }
}

/// The request by which any part posts a notification on the computer it
/// asks: from a window, the command line or another computer.
pub fn request(new: &New) -> crate::wire::Request {
    crate::wire::Request::List(new.words())
}

/// The key a program in Terminal `id` posts by: of its own, beside every
/// other's, until its Terminal ends.
pub fn program_key(id: u32, key: &str) -> String {
    format!("terminal {id}: {key}")
}

/// What a program in a Terminal posted is about: where it came from, which
/// its banner says before its own words.
pub fn program_about(id: u32) -> String {
    if id == 0 { "From a program".into() } else { format!("From Terminal {id}") }
}

/// Whether what a notification is about says it came from a program.
pub fn from_program(about: &str) -> bool {
    about == "From a program" || about.strip_prefix("From Terminal ").is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// The Terminal a program's key names.
fn program_of(key: &str) -> Option<u32> {
    key.strip_prefix("terminal ")?.split_once(": ")?.0.parse().ok()
}

/// The Terminal whose program's question one tells of: with that of a
/// Helper which it asks in its opener's chat, another than a press leads to.
pub fn asked_by(notice: &Notice) -> Option<u32> {
    program_of(&notice.key).filter(|_| notice.kind == Kind::Asks)
}

/// The most bytes each part keeps.
pub const TITLE: usize = 200;
const BODY: usize = 1000;
const LINK: usize = 2000;

/// The most bytes a `Request::List` carries in all its words: far more
/// than a notification's parts clipped, far less than a Core feels.
pub const LARGEST_REQUEST: usize = 8 << 10;

/// What is kept of a part: control characters as spaces, at most `most`
/// bytes, cut where a character ends.
pub fn clip(text: &str, most: usize) -> String {
    let mut one = String::with_capacity(text.len().min(most));
    for c in text.chars() {
        if one.len() + c.len_utf8() > most {
            break;
        }
        one.push(if c.is_control() && c != '\n' { ' ' } else { c });
    }
    one.trim().to_owned()
}

/// A notification as it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Counts up on its computer, never again the same.
    pub number: u64,
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub workspace: String,
    pub terminal: u32,
    pub link: String,
    pub key: String,
    /// What it is about as it was called then: its workspace's name, or its
    /// conversation's, which outlive what it was of.
    pub about: String,
    /// The second it came, by the clock of its computer.
    pub at: u64,
    pub read: bool,
}

/// How many are kept: the oldest go first.
pub const MOST: usize = 300;

/// The notifications of a computer, oldest first.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Notices {
    list: VecDeque<Notice>,
    /// Those the person marked unread, by their numbers: they stay so until
    /// the person looks there again.
    held: BTreeSet<u64>,
    next: u64,
    /// Counts each change.
    revision: u64,
}

impl Notices {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn unread(&self) -> usize {
        self.list.iter().filter(|notice| !notice.read).count()
    }

    /// How many of the kinds in `known` are unread.
    pub fn unread_of(&self, known: &[Kind]) -> usize {
        self.list.iter().filter(|notice| !notice.read && known.contains(&notice.kind)).count()
    }

    #[cfg(test)]
    pub fn all(&self) -> impl DoubleEndedIterator<Item = &Notice> {
        self.list.iter()
    }

    pub fn get(&self, number: u64) -> Option<&Notice> {
        self.list.iter().rev().find(|notice| notice.number == number)
    }

    /// A revision no window saw: after each one before, and after those
    /// of a Core before this one, whose were seconds of the clock at most.
    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1).max(crate::core::seconds());
    }

    /// Keeps one: in place of an older one with its key. Its number.
    pub fn post(&mut self, new: New, about: String, read: bool, now: u64) -> u64 {
        if !new.key.is_empty() {
            self.list.retain(|notice| notice.key != new.key);
        }
        self.next += 1;
        let number = self.next;
        let New { kind, title, body, workspace, terminal, link, key } = new;
        self.list.push_back(Notice { number, kind, title, body, workspace, terminal, link, key, about, at: now, read });
        while self.list.len() > MOST {
            self.list.pop_front();
        }
        let list = &self.list;
        self.held.retain(|held| list.iter().any(|notice| notice.number == *held));
        self.changed();
        number
    }

    /// Says anew what the one with `key` says under its title, read or not
    /// as it was and where it was: whether there is one.
    pub fn reword(&mut self, key: &str, body: String) -> bool {
        let Some(notice) = self.list.iter_mut().find(|notice| !key.is_empty() && notice.key == key) else { return false };
        if notice.body != body {
            notice.body = body;
            self.changed();
        }
        true
    }

    /// What was posted last of what the agent in Terminal `id` came to and
    /// nobody has read.
    pub fn waits_at(&self, id: u32) -> Option<&Notice> {
        self.list.iter().rev().find(|notice| notice.terminal == id && !notice.read && matches!(notice.kind, Kind::Done | Kind::Asks | Kind::Failed | Kind::Limit))
    }

    /// What nobody has read of Terminal `id` stays so until the person looks
    /// there, whatever is in it by now.
    pub fn hold(&mut self, id: u32) {
        let held = self.held.len();
        self.held.extend(self.list.iter().filter(|notice| notice.terminal == id && !notice.read).map(|notice| notice.number));
        if self.held.len() != held {
            self.changed();
        }
    }

    /// Whether anything of Terminal `id` stays unread until the person looks
    /// there.
    pub fn holds(&self, id: u32) -> bool {
        self.list.iter().any(|notice| notice.terminal == id && self.held.contains(&notice.number))
    }

    /// Marks one read or unread: whether it was not so already.
    pub fn mark(&mut self, number: u64, read: bool) -> bool {
        let Some(notice) = self.list.iter_mut().find(|notice| notice.number == number) else { return false };
        if read { self.held.remove(&number) } else { self.held.insert(number) };
        if notice.read == read {
            return false;
        }
        notice.read = read;
        self.changed();
        true
    }

    /// Marks read every one that `which` says: all, or those of what the
    /// person looked at.
    pub fn read_where(&mut self, which: impl Fn(&Notice) -> bool) -> bool {
        let mut any = false;
        for notice in self.list.iter_mut().filter(|notice| !notice.read && which(notice)) {
            notice.read = true;
            self.held.remove(&notice.number);
            any = true;
        }
        if any {
            self.changed();
        }
        any
    }

    /// Marks read every one that `which` says was seen, but for those the
    /// person marked unread since.
    pub fn seen_where(&mut self, which: impl Fn(&Notice) -> bool) -> bool {
        let held = std::mem::take(&mut self.held);
        let any = self.read_where(|notice| !held.contains(&notice.number) && which(notice));
        self.held = held;
        any
    }

    /// The person looks at what those are of that `which` says: seen again,
    /// also where they had marked it unread.
    pub fn looks_at(&mut self, which: impl Fn(&Notice) -> bool) {
        let list = &self.list;
        self.held.retain(|held| !list.iter().any(|notice| notice.number == *held && which(notice)));
    }

    /// Takes back what was told with `key`, which was not so.
    pub fn take_back(&mut self, key: &str) {
        let before = self.list.len();
        self.list.retain(|notice| notice.key != key);
        if self.list.len() != before {
            let list = &self.list;
            self.held.retain(|held| list.iter().any(|notice| notice.number == *held));
            self.changed();
        }
    }

    /// Lets the entries of programs whose Terminal is `gone` be replaced by
    /// none: a Terminal that gets the number later is another's.
    pub fn forget_programs(&mut self, gone: impl Fn(u32) -> bool) {
        let mut any = false;
        for notice in &mut self.list {
            if program_of(&notice.key).is_some_and(&gone) {
                notice.key.clear();
                any = true;
            }
        }
        if any {
            self.changed();
        }
    }

    /// The Terminals a Restore opened, each for the one of a Keeper before that
    /// sat there: a press goes to them by what `theirs`, the notifications that
    /// one left, says of the same notification.
    pub fn brought_back(&mut self, theirs: &Notices, opened: &std::collections::BTreeMap<u32, u32>) {
        let was: std::collections::BTreeMap<(u64, u64), u32> = theirs.list.iter().map(|notice| ((notice.number, notice.at), notice.terminal)).collect();
        let mut any = false;
        for notice in self.list.iter_mut().filter(|notice| notice.terminal == 0) {
            if let Some(new) = was.get(&(notice.number, notice.at)).and_then(|old| opened.get(old)) {
                (notice.terminal, any) = (*new, true);
            }
        }
        if any {
            self.changed();
        }
    }

    /// Terminal `id`, which a Restore opened, waits again to be brought back:
    /// what is said of it belongs to none until it is.
    pub fn wait_on(&mut self, id: u32) {
        let mut any = false;
        for notice in self.list.iter_mut().filter(|notice| notice.terminal == id) {
            (notice.terminal, any) = (0, true);
        }
        if any {
            self.changed();
        }
    }

    /// Where they are kept: beside Restore's file.
    pub fn path() -> Option<PathBuf> {
        crate::restore::path().map(|path| path.with_file_name("notifications"))
    }

    /// As kept. The Terminals are of the Keeper `owner` names: after a
    /// reboot the numbers are another's.
    pub fn encode(&self, owner: crate::restore::Owner) -> Vec<u8> {
        let mut w = Writer::default();
        w.tag(VERSION).u32(owner.0).u64(owner.1).u64(self.next).u32(self.list.len() as u32);
        for n in &self.list {
            let kind = Kind::ALL.iter().position(|kind| *kind == n.kind).unwrap_or(0) as u32;
            w.u64(n.number).u32(kind).str(&n.title).str(&n.body).str(&n.workspace).u32(n.terminal).str(&n.link).str(&n.key).str(&n.about).u64(n.at).u32(u32::from(n.read));
        }
        w.u32(self.held.len() as u32);
        for number in &self.held {
            w.u64(*number);
        }
        w.finish()
    }

    /// What a file says, as far as it reads, whose Terminals it names, and
    /// whether nothing was left out. Bytes that end too early are read up to
    /// there; what a later version adds at the end is left unread.
    pub fn decode(bytes: &[u8]) -> Option<(Notices, crate::restore::Owner, bool)> {
        let len = u32::from_le_bytes(*bytes.first_chunk::<4>()?) as usize;
        let body = &bytes[4..];
        let mut r = Reader(&body[..len.min(body.len())]);
        if r.u8()? != VERSION {
            return None;
        }
        let (owner, next, n) = ((r.u32()?, r.u64()?), r.u64()?, r.u32()?);
        let mut list = VecDeque::new();
        let mut one = || {
            let (number, kind) = (r.u64()?, r.u32()?);
            let (title, body, workspace, terminal) = (r.text()?, r.text()?, r.text()?, r.u32()?);
            let (link, key, about, at, read) = (r.text()?, r.text()?, r.text()?, r.u64()?, r.u32()? != 0);
            // One of a kind a later version added is passed by: the rest
            // are kept.
            Some(Kind::ALL.get(kind as usize).map(|&kind| Notice { number, kind, title, body, workspace, terminal, link, key, about, at, read }))
        };
        let all = (0..n).all(|_| one().map(|one| list.extend(one)).is_some());
        while list.len() > MOST {
            list.pop_front();
        }
        let next = list.iter().map(|notice| notice.number).max().unwrap_or(0).max(next);
        // Which the person marked unread: said since 0.33.1.
        let held = (0..r.u32().unwrap_or(0)).map_while(|_| r.u64()).filter(|held| list.iter().any(|notice| notice.number == *held)).collect();
        Some((Notices { list, held, next, revision: 0 }, owner, all && len == body.len()))
    }

    /// What the file says for the Keeper `owner`, and how it read. Those of the
    /// Terminals of another one name none until they are brought back.
    pub fn load(path: Option<&Path>, owner: Owner) -> (Notices, Says) {
        let (said, read) = path.map_or((None, Says::Nothing), Self::said);
        let Some((mut notices, theirs)) = said else { return (Notices::default(), read) };
        if theirs != owner {
            // Every Terminal named is of a Keeper before.
            notices.forget_programs(|_| true);
            notices.list.iter_mut().for_each(|notice| notice.terminal = 0);
        }
        // A Core started anew tells a revision no window saw before, so
        // that each asks for the list again; none while there is none, so
        // that a Sidebar has nothing of the list to tell.
        let revision = if notices.list.is_empty() { 0 } else { crate::core::seconds() };
        (Notices { revision, ..notices }, read)
    }

    /// What the file at `path` says, as the Keeper `owner` left it.
    pub fn read(path: &Path, owner: Owner) -> Option<Notices> {
        Self::said(path).0.filter(|(_, theirs)| *theirs == owner).map(|(notices, _)| notices)
    }

    /// What it says, and of which Keeper that is.
    fn said(path: &Path) -> (Option<(Notices, Owner)>, Says) {
        says(path, LARGEST, |bytes| Notices::decode(bytes).map(|(notices, owner, whole)| ((notices, owner), whole)))
    }

    /// These came since a moment in which the file could not be read, which said
    /// `before`: they are behind those.
    pub fn follow(&mut self, before: Notices) {
        let since = std::mem::replace(self, Notices { revision: self.revision, ..before });
        for notice in since.list {
            self.list.retain(|older| older.key.is_empty() || older.key != notice.key);
            self.next += 1;
            if since.held.contains(&notice.number) {
                self.held.insert(self.next);
            }
            self.list.push_back(Notice { number: self.next, ..notice });
        }
        self.list.drain(..self.list.len().saturating_sub(MOST));
        self.changed();
    }

    /// As the bell's list reads it, newest first: `{"version":1,
    /// "unread":N,"notifications":[{"number":…,"kind":"done",…}]}`.
    #[cfg(test)]
    pub fn json(&self, most: usize) -> String {
        self.json_of(most, &Kind::ALL, &|_| None)
    }

    /// The same of the kinds in `known` alone, and their unread count: what
    /// a client that knows those is told. One whose `workspace` is the id of
    /// a repository beside a workspace's first has that workspace's as
    /// `row`, as `row` tells it.
    pub fn json_of<'a>(&self, most: usize, known: &[Kind], row: &dyn Fn(&str) -> Option<&'a str>) -> String {
        use crate::json::quoted;
        let items: Vec<String> = self
            .list
            .iter()
            .rev()
            .filter(|n| known.contains(&n.kind))
            .take(most)
            .map(|n| {
                let row = row(&n.workspace).map(|row| format!(r#""row":{},"#, quoted(row))).unwrap_or_default();
                format!(
                    r#"{{"number":{},"kind":"{}","title":{},"body":{},"workspace":{},{row}"terminal":{},"link":{},"about":{},"at":{},"read":{}}}"#,
                    n.number,
                    n.kind.word(),
                    quoted(&n.title),
                    quoted(&n.body),
                    quoted(&n.workspace),
                    n.terminal,
                    quoted(&n.link),
                    quoted(&n.about),
                    n.at,
                    n.read
                )
            })
            .collect();
        format!(r#"{{"version":1,"unread":{},"revision":{},"notifications":[{}]}}"#, self.unread_of(known), self.revision, items.join(","))
    }
}

/// Bumped only when what an older version reads would be misread.
const VERSION: u8 = 1;

/// Far more than `MOST` take.
pub(crate) const LARGEST: u64 = 4 << 20;

/// Reads a file of at most `most` bytes, or nothing.
pub fn read_limited(path: &Path, most: u64) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(most + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= most).then_some(bytes)
}

/// A notification as a window reads it from the JSON of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub number: u64,
    pub kind: Kind,
    pub title: String,
    pub body: String,
    /// The row it is of, also where the computer names a repository of it.
    pub workspace: String,
    pub terminal: u32,
    pub link: String,
    pub about: String,
    pub at: u64,
    pub read: bool,
}

/// The list as the JSON of `notifications` says it, newest first: what
/// does not read is left out, as what a newer Core adds.
pub fn parse(json: &str) -> Option<(usize, Vec<Read>)> {
    use crate::json::{Kind as J, Value};
    let root = crate::json::parse(json)?;
    let raw = |value: Option<&Value>| value.and_then(|value| json.get(value.start..value.end)).unwrap_or_default();
    let number = |value: Option<&Value>| raw(value).parse::<u64>().unwrap_or(0);
    let unread = number(root.get("unread")) as usize;
    let J::Array(items) = &root.get("notifications")?.kind else { return None };
    let text = |item: &Value, name: &str| item.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let list = items
        .iter()
        .filter_map(|item| {
            Some(Read {
                number: number(item.get("number")),
                kind: Kind::named(item.get("kind")?.as_str()?)?,
                title: text(item, "title"),
                body: text(item, "body"),
                workspace: text(item, if item.get("row").is_some() { "row" } else { "workspace" }),
                terminal: u32::try_from(number(item.get("terminal"))).unwrap_or(0),
                link: text(item, "link"),
                about: text(item, "about"),
                at: number(item.get("at")),
                read: raw(item.get("read")) != "false",
            })
        })
        .collect();
    Some((unread, list))
}

/// How long ago, as the list says it: `now`, `4m`, `2h`, `3d`, `2w`.
pub fn age(now: u64, then: u64) -> String {
    let minutes = now.saturating_sub(then) / 60;
    match minutes {
        0 => "now".into(),
        1..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        1440..10080 => format!("{}d", minutes / 1440),
        _ => format!("{}w", minutes / 10080),
    }
}

/// The ways a notification rings: a sound, a notification of the system,
/// and a number on the Dock's icon; and whether it enters the bell's list at
/// all, In App (0.31), without which it rings in no way either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ways(u8);

impl Ways {
    pub const SOUND: Ways = Ways(1);
    pub const SYSTEM: Ways = Ways(2);
    pub const DOCK: Ways = Ways(4);
    pub const APP: Ways = Ways(8);
    const NAMED: [(Ways, &'static str); 3] = [(Ways::SOUND, "sound"), (Ways::SYSTEM, "system"), (Ways::DOCK, "dock")];
    /// The word of a kind that is not kept in the list at all.
    const UNLISTED: &'static str = "unlisted";

    pub fn has(self, way: Ways) -> bool {
        self.0 & way.0 != 0
    }

    pub fn with(self, way: Ways, on: bool) -> Ways {
        if on { Ways(self.0 | way.0) } else { Ways(self.0 & !way.0) }
    }

    /// As the settings file says them: `unlisted` where it is not In App,
    /// which a file of before never says, so that it reads as In App.
    pub fn words(self) -> String {
        let mut words: Vec<&str> = Ways::NAMED.iter().filter(|(way, _)| self.has(*way)).map(|(_, word)| *word).collect();
        // Its other ticks are kept as they were, for when it is In App again.
        if !self.has(Ways::APP) {
            words.insert(0, Ways::UNLISTED);
        }
        if words.is_empty() { "off".into() } else { words.join(" ") }
    }

    /// The ways it rings in fact: none where it is not In App.
    pub fn rung(self) -> Ways {
        if self.has(Ways::APP) { self } else { Ways::default() }
    }
}

/// The settings of what rings and of the rows made Done by themselves, as
/// the settings file names them.
pub const NAMES: [&str; 15] = [
    "ring-done", "ring-asks", "ring-failed", "ring-checks", "ring-tasks", "sound-file", "sound-volume", "quiet-hours", "done-when-merged", "done-after", "ring-limit",
    // A limit renewed, a banked reset about to end, and when each tells (0.31).
    "ring-renewed", "ring-resets", "renewed-when", "resets-when",
];

/// Which renewed limits are told: one that was used up, every weekly one,
/// or every one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenewedWhen {
    #[default]
    RanOut,
    Weekly,
    Every,
}

/// When a banked reset about to end is told: on its last day, or three
/// days before as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResetsWhen {
    #[default]
    LastDay,
    ThreeDays,
}

impl RenewedWhen {
    pub const ALL: [RenewedWhen; 3] = [RenewedWhen::RanOut, RenewedWhen::Weekly, RenewedWhen::Every];
    pub fn word(self) -> &'static str {
        match self {
            RenewedWhen::RanOut => "ran-out",
            RenewedWhen::Weekly => "weekly",
            RenewedWhen::Every => "every",
        }
    }
    pub fn words(self) -> &'static str {
        match self {
            RenewedWhen::RanOut => "Only One That Ran Out",
            RenewedWhen::Weekly => "Every Weekly Limit",
            RenewedWhen::Every => "Every Limit",
        }
    }
}

impl ResetsWhen {
    pub const ALL: [ResetsWhen; 2] = [ResetsWhen::LastDay, ResetsWhen::ThreeDays];
    pub fn word(self) -> &'static str {
        match self {
            ResetsWhen::LastDay => "last-day",
            ResetsWhen::ThreeDays => "three-days",
        }
    }
    pub fn words(self) -> &'static str {
        match self {
            ResetsWhen::LastDay => "On Its Last Day",
            ResetsWhen::ThreeDays => "Three Days Before, and on Its Last Day",
        }
    }
}

/// What rings, and when a row is made Done by itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Rings {
    /// The ways each kind rings, in the order of `Kind::ALL`.
    pub ways: [Ways; 8],
    pub renewed_when: RenewedWhen,
    pub resets_when: ResetsWhen,
    /// A sound of one's own, as written: empty for Moonship's.
    pub sound_file: String,
    /// How loud, from 0 to 100.
    pub volume: u8,
    /// When nothing sounds or comes up, in minutes from midnight: from and
    /// to, over midnight where from is later.
    pub quiet: Option<(u16, u16)>,
    /// A conversation whose pull request was merged is marked Done.
    pub done_when_merged: bool,
    /// One finished and untouched for so many days is marked Done.
    pub done_after: Option<u16>,
}

impl Default for Rings {
    fn default() -> Self {
        let all = Ways::SOUND.with(Ways::SYSTEM, true).with(Ways::DOCK, true).with(Ways::APP, true);
        let banner = Ways::SYSTEM.with(Ways::APP, true);
        Rings {
            // As before 0.29: every agent sounds, comes up and counts on the
            // Dock until it is seen, a plan's stop as the error it was told
            // as then; what other parts post only comes up. A limit renewed
            // comes up; a banked reset about to end rings as the limit's
            // stop does, as a person must not miss it (0.31).
            ways: [all, all, all, banner, banner, all, banner.with(Ways::SOUND, true), all],
            renewed_when: RenewedWhen::RanOut,
            resets_when: ResetsWhen::LastDay,
            sound_file: String::new(),
            volume: 100,
            quiet: None,
            done_when_merged: true,
            done_after: None,
        }
    }
}

/// `22:00` as minutes from midnight.
fn minutes(text: &str) -> Option<u16> {
    let (hours, minutes) = text.trim().split_once(':')?;
    let (hours, minutes): (u16, u16) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours < 24 && minutes < 60 && minutes.to_string().len() <= 2).then_some(hours * 60 + minutes)
}

/// Minutes from midnight as `08:30`.
pub fn clock(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

impl Rings {
    pub fn ways(&self, kind: Kind) -> Ways {
        let at = Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
        self.ways[at]
    }

    /// Whether `minute` of the day is in the quiet hours.
    pub fn quiet_at(&self, minute: u16) -> bool {
        match self.quiet {
            Some((from, to)) if from <= to => (from..to).contains(&minute),
            Some((from, to)) => minute >= from || minute < to,
            None => false,
        }
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let on_off = |value: &str| match value {
            "on" | "true" => Ok(true),
            "off" | "false" => Ok(false),
            _ => Err(format!("{name} is on or off, not {value:?}")),
        };
        if let Some(kind) = name.strip_prefix("ring-").and_then(Kind::named) {
            // In App unless it says it is not: a file of before never does.
            let mut ways = Ways::APP;
            if value.split([' ', ',']).any(|word| word == Ways::UNLISTED) {
                ways = Ways::default();
            }
            for word in value.split([' ', ',']).filter(|word| !word.is_empty() && *word != "off" && *word != Ways::UNLISTED) {
                let way = Ways::NAMED.iter().find(|(_, named)| *named == word).ok_or_else(|| format!("{name} is off, unlisted, or any of sound, system and dock, not {value:?}"))?;
                ways = ways.with(way.0, true);
            }
            let at = Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
            self.ways[at] = ways;
            return Ok(());
        }
        match name {
            "sound-file" => {
                if !value.is_empty() {
                    let path = sound_path(value).ok_or_else(|| format!("sound-file is empty for Moonship's own sounds, or a file's path, ~/ or full, not {value:?}"))?;
                    if !path.is_file() {
                        return Err(format!("there is no sound file at {}", path.display()));
                    }
                }
                self.sound_file = value.into();
            }
            "sound-volume" => {
                self.volume = value.trim_end_matches('%').parse().ok().filter(|v| *v <= 100).ok_or_else(|| format!("sound-volume is from 0 to 100, not {value:?}"))?;
            }
            "quiet-hours" => {
                self.quiet = match value {
                    "off" | "" => None,
                    _ => {
                        let (from, to) = value.split_once('-').ok_or_else(|| format!("quiet-hours is off, or from and to such as 22:00-08:00, not {value:?}"))?;
                        let (from, to) = minutes(from).zip(minutes(to)).filter(|(from, to)| from != to).ok_or_else(|| format!("quiet-hours is off, or from and to such as 22:00-08:00, not {value:?}"))?;
                        Some((from, to))
                    }
                }
            }
            "done-when-merged" => self.done_when_merged = on_off(value)?,
            "renewed-when" => {
                self.renewed_when = RenewedWhen::ALL.into_iter().find(|when| when.word() == value).ok_or_else(|| format!("renewed-when is ran-out, weekly or every, not {value:?}"))?;
            }
            "resets-when" => {
                self.resets_when = ResetsWhen::ALL.into_iter().find(|when| when.word() == value).ok_or_else(|| format!("resets-when is last-day or three-days, not {value:?}"))?;
            }
            "done-after" => {
                self.done_after = match value {
                    "off" => None,
                    _ => Some(value.trim_end_matches(" days").trim_end_matches(" day").parse().ok().filter(|days| (1..=90).contains(days)).ok_or_else(|| format!("done-after is off, or days from 1 to 90, not {value:?}"))?),
                }
            }
            _ => return Err(format!("no setting called {name:?}")),
        }
        Ok(())
    }

    /// Leaves a setting as it is in `now`.
    pub fn keep(&mut self, name: &str, now: &Rings) {
        if let Some(kind) = name.strip_prefix("ring-").and_then(Kind::named) {
            let at = Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
            self.ways[at] = now.ways[at];
            return;
        }
        match name {
            "sound-file" => self.sound_file.clone_from(&now.sound_file),
            "sound-volume" => self.volume = now.volume,
            "quiet-hours" => self.quiet = now.quiet,
            "done-when-merged" => self.done_when_merged = now.done_when_merged,
            "done-after" => self.done_after = now.done_after,
            "renewed-when" => self.renewed_when = now.renewed_when,
            "resets-when" => self.resets_when = now.resets_when,
            _ => {}
        }
    }

    /// The sound of one's own, where there is one.
    pub fn sound(&self) -> Option<PathBuf> {
        (!self.sound_file.is_empty()).then(|| sound_path(&self.sound_file)).flatten()
    }
}

/// The file a `sound-file` setting names: `~/` is the home folder.
fn sound_path(value: &str) -> Option<PathBuf> {
    match value.strip_prefix("~/") {
        Some(rest) => Some(PathBuf::from(std::env::var_os("HOME")?).join(rest)),
        None if value.starts_with('/') => Some(PathBuf::from(value)),
        None => None,
    }
}

/// As the settings file says them.
impl std::fmt::Display for Rings {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        // An agent's kinds together, as the page shows them.
        for kind in [Kind::Done, Kind::Asks, Kind::Failed, Kind::Limit, Kind::Renewed, Kind::Resets, Kind::Checks, Kind::Tasks] {
            writeln!(f, "ring-{} = {}", kind.word(), self.ways(kind).words())?;
        }
        writeln!(f, "renewed-when = {}", self.renewed_when.word())?;
        writeln!(f, "resets-when = {}", self.resets_when.word())?;
        // An empty value as the file writes one: no space after the sign.
        if self.sound_file.is_empty() {
            writeln!(f, "sound-file =")?;
        } else {
            writeln!(f, "sound-file = {}", self.sound_file)?;
        }
        writeln!(f, "sound-volume = {}", self.volume)?;
        match self.quiet {
            Some((from, to)) => writeln!(f, "quiet-hours = {}-{}", clock(from), clock(to))?,
            None => writeln!(f, "quiet-hours = off")?,
        }
        writeln!(f, "done-when-merged = {}", if self.done_when_merged { "on" } else { "off" })?;
        match self.done_after {
            Some(days) => writeln!(f, "done-after = {days}"),
            None => writeln!(f, "done-after = off"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_is_told_and_counts_the_kinds_it_knows_and_one_that_says_none_those_before_0_31() {
        let mut notices = Notices::default();
        notices.post(New::new(Kind::Checks, "Checks failed"), String::new(), false, 1);
        notices.post(New::new(Kind::Renewed, "Codex can work again"), String::new(), false, 2);
        let old = notices.json_of(MOST, &known(None), &|_| None);
        assert_eq!(parse(&old).map(|(unread, list)| (unread, list.len())), Some((1, 1)));
        let [word, kinds] = kinds_words();
        assert_eq!(word, KINDS);
        let all = notices.json_of(MOST, &known(Some(&kinds)), &|_| None);
        assert_eq!(parse(&all).map(|(unread, list)| (unread, list.len())), Some((2, 2)));
        // A word of a kind not known yet is passed by.
        assert_eq!(known(Some("checks,later-kind")), [Kind::Checks]);
    }

    #[test]
    fn notifications_read_back_from_their_file_and_the_bells_json_bounded_and_whatever_is_cut() {
        let mut notices = Notices::default();
        for at in 0..(MOST as u64 + 5) {
            notices.post(New::new(Kind::Done, format!("Claude finished {at}")).workspace("ws").terminal(3), "fix \"login\"".into(), false, at);
        }
        assert_eq!(notices.all().count(), MOST);
        notices.post(New::new(Kind::Checks, "Checks failed").key("pr-42"), String::new(), false, 900);
        notices.post(New::new(Kind::Checks, "Checks passed").key("pr-42"), String::new(), true, 901);
        assert_eq!(notices.all().filter(|n| n.key == "pr-42").count(), 1);
        let first = notices.all().next().unwrap().number;
        assert!(notices.mark(first, true));
        let owner = (5, 6);
        let bytes = notices.encode(owner);
        let (back, theirs, whole) = Notices::decode(&bytes).unwrap();
        assert_eq!((back.list.clone(), back.next, theirs, whole), (notices.list.clone(), notices.next, owner, true));
        // Cut anywhere all that stands before is there.
        let mut before = 0;
        for end in 17..bytes.len() {
            let Some((back, _, _)) = Notices::decode(&bytes[..end]) else { continue };
            assert!(back.list.len() >= before && notices.list.iter().zip(&back.list).all(|(was, is)| was == is), "{end}");
            before = back.list.len();
        }
        assert_eq!(before, MOST);
        // One of a kind a later version adds is passed by, and the others
        // are kept: its kind's number follows the header's 29 bytes and the
        // first one's own number.
        let mut two = Notices::default();
        two.post(New::new(Kind::Limit, "Claude Code reached its 5-hour limit").terminal(3), String::new(), false, 1);
        two.post(New::new(Kind::Done, "Claude Code finished").terminal(4), String::new(), false, 2);
        let mut later = two.encode(owner);
        assert_eq!(later[37..41], 5u32.to_le_bytes());
        later[37..41].copy_from_slice(&99u32.to_le_bytes());
        let (back, _, _) = Notices::decode(&later).unwrap();
        assert_eq!(back.list.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["Claude Code finished"]);
        // One of a repository goes with the row that the computer names.
        let row = |id: &str| (id == "ws").then_some("its row");
        let of = |json: &str| parse(json).unwrap().1[1].workspace.clone();
        assert_eq!((of(&notices.json(50)), of(&notices.json_of(50, &Kind::ALL, &row))), ("ws".into(), "its row".into()));
        let (unread, read) = parse(&notices.json(50)).unwrap();
        assert_eq!((unread, read.len()), (notices.unread(), 50));
        assert_eq!((read[0].title.as_str(), read[0].read), ("Checks passed", true));
        assert_eq!(read[1].about, "fix \"login\"");
        // What a part sends is cut to size, and one without a title is none.
        let long = New::new(Kind::Tasks, "x".repeat(5000)).body("\u{1b}[31mred");
        let back = New::from_words(&long.words()[1..]).unwrap();
        assert_eq!((back.title.len(), back.body.as_str()), (TITLE, "[31mred"));
        assert_eq!(New::from_words(&["tasks".into(), "  ".into()]), None);
        assert_eq!(New::from_words(&["bells".into(), "Hi".into()]), None);
    }

    /// What the person marked unread stays so, past a restart too, until
    /// they look there again or read it themselves.
    #[test]
    fn one_marked_unread_stays_so_until_the_person_looks_there_again() {
        let mut notices = Notices::default();
        let done = notices.post(New::new(Kind::Done, "Claude Code finished").terminal(3), String::new(), false, 1);
        notices.post(New::new(Kind::Done, "Codex finished").terminal(4), String::new(), false, 2);
        let owner = (5, 6);
        // A file of before 0.33.1 ends with its last notification.
        let mut older = notices.encode(owner);
        older.truncate(older.len() - 4);
        let len = older.len() as u32 - 4;
        older[..4].copy_from_slice(&len.to_le_bytes());
        assert_eq!(Notices::decode(&older).unwrap().0.list, notices.list);
        assert!(notices.seen_where(|_| true) && notices.unread() == 0);
        assert!(notices.mark(done, false));
        assert!(!notices.seen_where(|_| true) && notices.unread() == 1);
        let (mut back, _, _) = Notices::decode(&notices.encode(owner)).unwrap();
        assert!(!back.seen_where(|_| true));
        // Looked at elsewhere it stays; looked at there it is read.
        back.looks_at(|notice| notice.terminal == 4);
        assert!(!back.seen_where(|_| true));
        back.looks_at(|notice| notice.terminal == 3);
        assert!(back.seen_where(|_| true) && back.unread() == 0);
        // Read by the person, one by one or all at once, none is held.
        for all in [false, true] {
            notices.mark(done, false);
            if all { notices.read_where(|_| true) } else { notices.mark(done, true) };
            assert!(notices.held.is_empty() && notices.unread() == 0);
        }
        // Nor one that another took the place of.
        notices.mark(done, false);
        for at in 0..MOST as u64 {
            notices.post(New::new(Kind::Done, "Codex finished"), String::new(), true, at);
        }
        assert!(notices.held.is_empty());
    }

    #[test]
    fn a_post_keeps_a_workspace_only_by_its_id_and_every_part_clipped_by_bytes() {
        let words = |workspace: String, title: String| -> Vec<String> { vec!["tasks".into(), title, "body".into(), workspace, "0".into(), "https://example.com".into(), "key".into()] };
        // A word of hundreds of kilobytes where the workspace stands is no
        // workspace, and is not kept.
        let new = New::from_words(&words("a".repeat(100_000), "hi".into())).unwrap();
        assert_eq!(new.workspace, "");
        let id = "0123456789ABCDEF0123456789abcdef";
        assert_eq!(New::from_words(&words(id.into(), "hi".into())).unwrap().workspace, id.to_ascii_lowercase());
        // Four bytes a character: cut by bytes, where a character ends.
        let new = New::from_words(&words(String::new(), "𝄞".repeat(1000))).unwrap();
        assert_eq!((new.title.len(), new.title.chars().count()), (TITLE, TITLE / 4));
        let new = New::from_words(&words(String::new(), format!("a{}", "é".repeat(300)))).unwrap();
        assert!(new.title.len() <= TITLE && new.title.len() >= TITLE - 1, "{}", new.title.len());
        // What a part sends of the largest it may stays under what the Core
        // takes.
        let largest = New::new(Kind::Checks, "𝄞".repeat(10_000)).body("b".repeat(50_000)).workspace(id).link("l".repeat(50_000)).key("k".repeat(9_000));
        assert!(largest.words().iter().map(String::len).sum::<usize>() < LARGEST_REQUEST);
    }

    #[test]
    fn three_hundred_short_notifications_read_back_from_their_file() {
        let mut notices = Notices::default();
        for at in 0..MOST as u64 {
            notices.post(New::from_words(&["tasks".into(), "ok".into()]).unwrap(), String::new(), false, at);
        }
        let owner = (5, 6);
        let (back, _, _) = Notices::decode(&notices.encode(owner)).expect("the file reads");
        assert_eq!((back.list.len(), back.next), (MOST, MOST as u64));
    }

    #[test]
    fn a_programs_entry_is_replaced_by_none_once_its_terminal_ended_or_was_of_a_keeper_before() {
        let post = |notices: &mut Notices, title: &str| notices.post(New::new(Kind::Checks, title).key(program_key(7, "pr-7")), program_about(7), false, 1);
        let titles = |notices: &Notices| notices.all().map(|n| n.title.clone()).collect::<Vec<_>>();
        let mut notices = Notices::default();
        post(&mut notices, "First");
        post(&mut notices, "Second");
        assert_eq!(titles(&notices), ["Second"]);
        // Terminal 7 ended: a later Terminal 7 is another program.
        notices.forget_programs(|id| id == 7);
        post(&mut notices, "Third");
        assert_eq!(titles(&notices), ["Second", "Third"]);
        // Kept by a Keeper before a reboot: every Terminal named is gone.
        let path = std::env::temp_dir().join(format!("moonship-notices-{}", std::process::id()));
        std::fs::write(&path, notices.encode((1, 1))).unwrap();
        let (mut loaded, whole) = Notices::load(Some(&path), (2, 2));
        assert_eq!(whole, Says::Whole);
        std::fs::remove_file(&path).unwrap();
        post(&mut loaded, "Fourth");
        assert_eq!(titles(&loaded), ["Second", "Third", "Fourth"]);
        assert!(from_program(&program_about(7)) && from_program(&program_about(0)) && !from_program("From Terminal") && !from_program("Orbit"));
    }

    #[test]
    fn a_link_is_kept_only_as_a_whole_page_on_the_web() {
        let link = |link: &str| New::from_words(&["checks".into(), "t".into(), String::new(), String::new(), "0".into(), link.into()]).unwrap().link;
        for gone in ["javascript:alert(1)", "file:///etc/hosts", "HTTP://example.com", "https://example.com/a\u{7}b", "https://a b", "https://example.com/\nx"] {
            assert_eq!(link(gone), "", "{gone:?}");
        }
        assert_eq!(link("https://example.com/pull/7"), "https://example.com/pull/7");
    }
}
