//! Where every Terminal sits: the Sidebar's order, the Splits, the Pins, the
//! Helpers, and what the user has not looked at yet. The Core keeps it and
//! answers for it; the Keeper holds it as bytes it never reads, so that it
//! survives the Core's crashes; the App shows it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::rows::Wrote;
use crate::wire::{Reader, Writer};

/// A Sidebar row, or a part of a Split: a Terminal, or parts side by side
/// (a row) or one above another (a column), each with its share of the
/// space as a weight. A row or a column has two parts or more, none of its
/// own kind, and weights with no common divisor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Terminal(u32),
    Row(Vec<(Node, u64)>),
    Column(Vec<(Node, u64)>),
}

/// The side of a Terminal another joins it on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

impl Side {
    pub fn named(name: &str) -> Option<Side> {
        Some(match name {
            "left" => Side::Left,
            "right" => Side::Right,
            "up" => Side::Up,
            "down" => Side::Down,
            _ => return None,
        })
    }

    fn code(self) -> u32 {
        self as u32
    }

    fn from_code(code: u32) -> Option<Side> {
        [Side::Left, Side::Right, Side::Up, Side::Down].get(code as usize).copied()
    }
}

/// Claude Code in a Terminal no longer shows the conversation its process
/// told of, or not in that process.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Away {
    /// That process.
    from: i32,
    shows: Option<Untold>,
    /// Its list of sessions stands there, or what comes after it is not known
    /// yet: `shows` is the one it goes back to.
    listed: bool,
    /// `shows` is the one its process told of, which goes on in the
    /// background: it goes by the name it was told by.
    own: bool,
    /// The conversation of another Terminal stands there, opened from the
    /// list: this one's own is `shows`, which this calls by its name.
    anothers: Option<String>,
}

/// A conversation a Terminal shows that nothing in it told of, as one that
/// runs in the background: its process, session and folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Untold {
    pub pid: i32,
    pub session: String,
    pub folder: String,
}

/// A conversation an agent's own program shows in a Terminal: whose it is,
/// the process it goes on in, its session and its folder, if told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversation {
    pub agent: &'static str,
    pub pid: i32,
    pub session: String,
    pub folder: Option<String>,
}

/// How a program in a Terminal said it may be resumed after a reboot (OSC
/// 7577).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    /// When the program started, in microseconds since 1970: a later
    /// process given its number is not it.
    pub started: u64,
    /// How far below the Terminal's own program it ran: the protocol
    /// prefers the nearest.
    pub depth: u32,
    /// The user Moonship ran as when it heard the report: Moonship running
    /// as anyone else resumes nothing of it.
    pub uid: u32,
    /// When it last reported, by its own clock: anything it sent earlier
    /// is not heard.
    pub time: u64,
    /// The command that resumes it; none once it said there is none.
    pub argv: Vec<String>,
    /// The folder the report said to run the command in, if it said: once
    /// it is gone, the program is not resumed.
    pub cwd: String,
    /// The folder the program worked in when it reported, if the report
    /// said none: once it is gone, its Terminal's stands in.
    pub folder: String,
}

/// A Terminal's secret, which no debugging output shows.
#[derive(Clone, PartialEq, Eq)]
struct Secret(String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Secret")
    }
}

/// A Helper shares its opener's place in the Main area. Keep both directions
/// so that walking a branch never has to scan the other Terminals.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Helpers {
    parents: BTreeMap<u32, u32>,
    children: BTreeMap<u32, Vec<u32>>,
}

impl Helpers {
    fn add(&mut self, id: u32, parent: u32) {
        self.parents.insert(id, parent);
        self.children.entry(parent).or_default().push(id);
    }

    fn detach(&mut self, id: u32) -> bool {
        let Some(parent) = self.parents.remove(&id) else { return false };
        if let Some(children) = self.children.get_mut(&parent) {
            children.retain(|&child| child != id);
            if children.is_empty() {
                self.children.remove(&parent);
            }
        }
        true
    }

    pub fn parent(&self, id: u32) -> Option<u32> {
        self.parents.get(&id).copied()
    }

    pub fn root(&self, mut id: u32) -> u32 {
        while let Some(parent) = self.parent(id) {
            id = parent;
        }
        id
    }

    pub fn children(&self, id: u32) -> &[u32] {
        self.children.get(&id).map_or(&[], Vec::as_slice)
    }

    /// In Sidebar order, with the depth below `id`. A chain of programs
    /// opening one another never recurses on the process stack.
    pub fn descendants(&self, id: u32) -> impl Iterator<Item = (u32, usize)> {
        self.branch(id, |_| true)
    }

    /// Skip whole branches that are folded or being dragged.
    pub fn branch(&self, id: u32, expanded: impl Fn(u32) -> bool) -> impl Iterator<Item = (u32, usize)> {
        let mut next = Vec::new();
        let extend = move |next: &mut Vec<_>, id, depth| {
            if expanded(id) {
                next.extend(self.children(id).iter().rev().map(|&child| (child, depth)));
            }
        };
        extend(&mut next, id, 1);
        std::iter::from_fn(move || {
            let (child, depth) = next.pop()?;
            extend(&mut next, child, depth + 1);
            Some((child, depth))
        })
    }

    pub fn in_order(&self, roots: Vec<u32>) -> Vec<u32> {
        if self.parents.is_empty() {
            return roots;
        }
        let mut all = Vec::with_capacity(roots.len() + self.parents.len());
        for root in roots {
            all.push(root);
            all.extend(self.descendants(root).map(|(id, _)| id));
        }
        all
    }

    /// Older readers expect one place per Terminal. Give each Helper a
    /// Tab of its own on the wire and in the Keeper's copy of the layout.
    fn write_rows(&self, rows: &[Node], w: &mut Writer) {
        w.u32((rows.len() + self.parents.len()) as u32);
        for row in rows {
            row.encode(w);
        }
        for &id in self.parents.keys() {
            Node::Terminal(id).encode(w);
        }
    }

    fn write(&self, w: &mut Writer) {
        w.u32(self.parents.len() as u32);
        for (&id, &parent) in &self.parents {
            w.u32(id).u32(parent);
        }
    }

    /// Who opened whom. One that cannot have been is left out, which `whole`
    /// tells, and its Terminal stays the row it is given.
    fn read(r: &mut Reader, rows: &mut Vec<Node>, whole: &mut bool) -> Option<Self> {
        let mut helpers = Self::default();
        let n = r.u32()?;
        if n == 0 {
            return Some(helpers);
        }
        let mut ids = Vec::new();
        rows.iter().for_each(|row| row.terminals(&mut ids));
        let ids: BTreeSet<_> = ids.into_iter().collect();
        for _ in 0..n {
            let (id, parent) = (r.u32()?, r.u32()?);
            // The opener always came first, including on Restore. This
            // rules out cycles even in a file written by someone else.
            if id <= parent || !ids.contains(&parent) || !ids.contains(&id) || helpers.parent(id).is_some() {
                *whole = false;
                continue;
            }
            helpers.add(id, parent);
        }
        let before = rows.len();
        rows.retain(|row| !matches!(row, Node::Terminal(id) if helpers.parent(*id).is_some()));
        if before - rows.len() == helpers.parents.len() {
            return Some(helpers);
        }
        // Older versions also put Helpers inside Splits. Remove them in
        // one walk, preserving the relative shares of the other Panes.
        *rows = std::mem::take(rows)
            .into_iter()
            .filter_map(|row| row.without_where(&|id| helpers.parent(id).is_some()))
            .collect();
        Some(helpers)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// The Sidebar's rows in the order the user gave them: a Terminal alone
    /// is a Tab, a row or a column a Split. Pinned rows are shown first.
    rows: Vec<Node>,
    pinned: BTreeSet<u32>,
    helpers: Helpers,
    /// Agents Blocked, Done or in error that the user has not looked at.
    unseen: BTreeSet<u32>,
    /// The Status each Agent was last judged in, so that a Status seen
    /// again, as when a rebuilt screen replays its output, marks nothing.
    judged: BTreeMap<u32, vt::Status>,
    /// The Terminal the Main area shows.
    focus: Option<u32>,
    /// How many times each Agent came to need the user: it only rises, so
    /// that the App sounds every time, however quickly the next follows,
    /// and never twice for one time, whatever it was told twice.
    marks: BTreeMap<u32, u64>,
    /// The program each Terminal was opened to run, which names it in the
    /// Sidebar until its program gives it a title.
    programs: BTreeMap<u32, String>,
    /// The profile each Terminal's agent was started through, by its id:
    /// what comes back after a reboot, or goes on in its place as a chat or
    /// in a Terminal, is the same agent in the same home.
    profiles: BTreeMap<u32, String>,
    /// The arguments each of those starts was given of its own.
    extras: BTreeMap<u32, String>,
    /// The Status guessed for each Agent that asks for attention but
    /// reports no Status, with what it asked for.
    inferred: BTreeMap<u32, (vt::Status, String)>,
    /// What goes on in each Terminal with an Agent, and since when, in
    /// seconds since 1970: 0 where no Core saw it begin.
    since: BTreeMap<u32, (Phase, u64)>,
    /// The process group the Core last saw run in front of each Terminal's
    /// shell while an Agent there was watched: a Core that comes after a
    /// crash finds the shell in front again and knows it left meanwhile.
    fronts: BTreeMap<u32, i32>,
    /// The Terminals whose records are what a program found gone left: a
    /// new request for attention supersedes them.
    gone: BTreeSet<u32>,
    /// The folder each Terminal's program was last seen working in, which
    /// it comes back in after a reboot.
    folders: BTreeMap<u32, String>,
    /// Unlike folders, membership is fixed at launch and shared by Helpers.
    pub workspaces: BTreeMap<u32, String>,
    /// Where those stand, as whoever knows it said before one closes: kept
    /// nowhere.
    pub stands: BTreeMap<String, Stands>,
    /// Each Terminal's secret, which the programs in it sign their reports
    /// of how to resume them with: kept for every Core that comes after,
    /// and never on disk.
    tokens: BTreeMap<u32, Secret>,
    /// How the programs in each Terminal said they may be resumed, by
    /// process.
    resumes: BTreeMap<u32, BTreeMap<i32, Resume>>,
    /// What the Terminals show whose Claude Code left its own conversation
    /// to the background. Kept nowhere: each Core finds it out.
    away: BTreeMap<u32, Away>,
    /// The agents' programs whose server others can join; found again by
    /// each Core.
    served: BTreeSet<i32>,
    /// What the Terminals show whose Codex does not tell. Kept nowhere, too:
    /// after a reboot it would be resumed without the options it had.
    untold: BTreeMap<u32, Untold>,
    /// The conversation a Pi shows in which nothing was said yet, as its chat
    /// told: Pi itself tells of one with its first message. Kept nowhere, too.
    unsaid: BTreeMap<u32, Untold>,
    /// What the conversation is called that the Antigravity in each Terminal
    /// shows, as it sets no title; found again by each Core.
    called: BTreeMap<u32, String>,
    /// What each chat called its conversation in its own title, kept for
    /// while its agent's own program has the Terminal and tells none
    /// (0.30); found again by each Core.
    chat_called: BTreeMap<u32, String>,
    /// The name the user gave each Terminal, which the Sidebar shows in
    /// place of its title: it names the Terminal, not what runs in it, so
    /// it comes back after a reboot, as Rex brings back its panes' labels.
    names: BTreeMap<u32, String>,
    /// The live Keeper holds these for the next Core. restorable() omits them.
    pub consultations: crate::consult::Book,
    pub questions: crate::questions::Open,
    pub launches: crate::launch::Recent,
}

/// Where a workspace stands: its folder, and that of its project; "" where
/// it is in none. What is open in one folder are the tabs of one strip.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stands {
    pub folder: String,
    pub project: String,
}

/// What goes on in an Agent, as far as it matters since when. One that is
/// done rests, also once it calls itself idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Rests,
    Works,
    Asks,
    Failed,
    Ended,
}

/// How an agent at rest stands: whether it failed, since which second, what it
/// was told to have come to, and whether nobody has looked at that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stood {
    pub phase: Phase,
    pub since: u64,
    pub came_to: Option<vt::Status>,
    pub unseen: bool,
}

const PHASES: [Phase; 5] = [Phase::Rests, Phase::Works, Phase::Asks, Phase::Failed, Phase::Ended];

/// The most characters a name of a Terminal has: far more than a row of the
/// Sidebar shows.
pub const NAME_MAX: usize = 256;

impl Layout {
    /// A new Terminal: a Tab at the end of the Sidebar.
    pub fn add(&mut self, id: u32) {
        self.rows.push(Node::Terminal(id));
    }

    pub fn opener(&self, id: u32) -> Option<u32> { self.helpers.parent(id) }

    /// Opening a Helper changes neither the focus nor any Pane's size.
    pub fn add_helper(&mut self, id: u32, parent: u32) {
        self.helpers.add(id, parent);
    }

    pub fn contains(&self, id: u32) -> bool {
        self.helpers.parent(id).is_some() || self.rows.iter().any(|row| row.contains(id))
    }

    /// Every Terminal, in the order the Sidebar shows them.
    pub fn terminals(&self) -> Vec<u32> {
        self.helpers.in_order(self.roots())
    }

    fn roots(&self) -> Vec<u32> {
        let mut all = Vec::new();
        for row in self.shown() {
            row.terminals(&mut all);
        }
        all
    }

    /// The whole branch, in the order to close it, leaves first.
    pub fn helpers_of(&self, id: u32) -> Vec<u32> {
        let mut ids: Vec<_> = self.helpers.descendants(id).map(|(id, _)| id).collect();
        ids.reverse();
        ids
    }

    /// Makes `id` a Pane on `side` of `target`, in `target`'s Split or a new
    /// one in `target`'s place.
    pub fn join(&mut self, id: u32, target: u32, side: Side) -> Result<(), String> {
        if id == target {
            return Err("a Terminal cannot join itself".into());
        }
        for t in [id, target] {
            self.check(t)?;
        }
        // An explicit Split takes both participants out of their
        // openers' branches. Their own Helpers follow them.
        let mut joined = self.clone();
        if joined.helpers.parent(target).is_some() {
            joined.tab(target, None)?;
        }
        joined.detach(id);
        joined.insert(id, target, side);
        if joined.rows[joined.row_of(target)].depth() > DEEPEST {
            return Err("there are too many Splits inside one another here".into());
        }
        *self = joined;
        Ok(())
    }

    /// Makes `id` a Tab at `at` in the Sidebar's order, counted from 1, or
    /// right after the Split it leaves.
    pub fn tab(&mut self, id: u32, at: Option<usize>) -> Result<(), String> {
        self.check(id)?;
        let mut from = self.row_of(self.helpers.root(id));
        if self.helpers.detach(id) {
            from += 1;
            self.rows.insert(from, Node::Terminal(id));
        } else if self.rows[from] != Node::Terminal(id) {
            let rest = self.rows.remove(from).without(id).expect("a Split has two Panes or more");
            self.rows.insert(from, rest);
            from += 1;
            self.rows.insert(from, Node::Terminal(id));
        }
        if let Some(at) = at {
            self.move_row(from, at);
        }
        Ok(())
    }

    /// Moves the Tab or the Split `id` is in to `at` in the Sidebar's order,
    /// counted from 1.
    pub fn move_to(&mut self, id: u32, at: usize) -> Result<(), String> {
        self.check(id)?;
        if self.helpers.parent(id).is_some() {
            return self.tab(id, Some(at));
        }
        self.move_row(self.row_of(id), at);
        Ok(())
    }

    /// Puts the divider on `side` of the part `id` is in, in the innermost
    /// row (for left and right) or column (for up and down) that has one
    /// there, `at` millionths of the way across it. Neither part it divides
    /// is ever left without space.
    pub fn divide(&mut self, id: u32, side: Side, at: u32) -> Result<(), String> {
        self.check(id)?;
        if self.helpers.parent(id).is_some() {
            return Err(format!("terminal {id} is a Helper and has no divider"));
        }
        let row = self.row_of(id);
        if self.rows[row] == Node::Terminal(id) {
            return Err(format!("terminal {id} is a Tab: it shares its space with nothing"));
        }
        let mut found = None;
        divider(&self.rows[row], id, side, &mut Vec::new(), &mut found);
        let place = match side {
            Side::Left => "left of",
            Side::Right => "right of",
            Side::Up => "above",
            Side::Down => "below",
        };
        let (path, before) = found.ok_or(format!("no divider {place} terminal {id}"))?;
        let mut node = &mut self.rows[row];
        for i in path {
            let (Node::Row(parts) | Node::Column(parts)) = node else { unreachable!("a path runs through Splits") };
            node = &mut parts[i].0;
        }
        let (Node::Row(parts) | Node::Column(parts)) = node else { unreachable!("a divider divides a Split") };
        divide_at(parts, before, at);
        let split = std::mem::replace(&mut self.rows[row], Node::Terminal(id));
        self.rows[row] = split.normalized();
        Ok(())
    }

    /// Gives every part of each row and column of the Split `id` is in the
    /// same share: as Ghostty's Equalize Splits weighs each part by its
    /// Terminals along the row or column, and a row holds no row, nor a
    /// column a column, that is one each.
    pub fn balance(&mut self, id: u32) -> Result<(), String> {
        self.check(id)?;
        if self.helpers.parent(id).is_some() {
            return Err(format!("terminal {id} is a Helper and has no divider"));
        }
        let row = self.row_of(id);
        if self.rows[row] == Node::Terminal(id) {
            return Err(format!("terminal {id} is a Tab: it shares its space with nothing"));
        }
        self.rows[row].balance();
        Ok(())
    }

    fn row_of(&self, id: u32) -> usize {
        self.rows.iter().position(|row| row.contains(id)).expect("checked")
    }

    /// Moves a row to position `at` of the Sidebar, counted from 1, among
    /// the rows pinned as it is, or not pinned as it is: the others keep
    /// their places in the user's order, which pinning never changes.
    fn move_row(&mut self, from: usize, at: usize) {
        let row = self.rows.remove(from);
        let roots = self.pinned_roots();
        let pinned = |row: &Node| roots.iter().any(|&id| row.contains(id));
        let group = pinned(&row);
        let same: Vec<usize> = (0..self.rows.len()).filter(|&i| pinned(&self.rows[i]) == group).collect();
        let Some(&last) = same.last() else {
            return self.rows.insert(from, row);
        };
        // The pinned rows are shown first.
        let before = if group { 0 } else { self.rows.len() - same.len() };
        let k = (at.max(1) - 1).saturating_sub(before);
        let index = same.get(k).copied().unwrap_or(last + 1);
        self.rows.insert(index, row);
    }

    /// Pins or unpins a Terminal: a pinned Pane keeps its whole Split on top.
    pub fn pin(&mut self, id: u32, pinned: bool) -> Result<(), String> {
        self.check(id)?;
        if pinned {
            self.pinned.insert(id);
        } else {
            self.pinned.remove(&id);
        }
        Ok(())
    }

    pub fn is_pinned(&self, id: u32) -> bool {
        self.pinned.contains(&id)
    }

    /// The Main area shows `id`, and the user looks at it: it leaves the
    /// Attention strip.
    pub fn focus(&mut self, id: u32) -> Result<(), String> {
        self.check(id)?;
        self.focus = Some(id);
        self.unseen.remove(&id);
        Ok(())
    }

    /// The front goes on to `id`, and nobody comes there by it: what it told
    /// waits unseen as it did.
    pub fn hand_front(&mut self, id: u32) -> Result<(), String> {
        self.check(id)?;
        self.focus = Some(id);
        Ok(())
    }

    /// What `id` told was read elsewhere than in a window: it is seen, and
    /// the front stays where it is.
    pub fn saw(&mut self, id: u32) -> Result<(), String> {
        self.check(id)?;
        self.unseen.remove(&id);
        Ok(())
    }

    /// Return to a Helper's opener. Surviving branches become Tabs,
    /// still with their own Helpers, in the place their opener leaves.
    pub fn remove(&mut self, id: u32) {
        if self.focus == Some(id) {
            self.focus = self.helpers.parent(id).or_else(|| self.neighbor(id));
        }
        if let Some(children) = self.helpers.children.remove(&id) {
            let root = self.helpers.root(id);
            let row = self.row_of(root);
            let after = row + usize::from(self.rows[row] != Node::Terminal(id));
            for child in &children {
                self.helpers.parents.remove(child);
            }
            self.rows.splice(after..after, children.into_iter().map(Node::Terminal));
        }
        self.detach(id);
        self.pinned.remove(&id);
        self.unseen.remove(&id);
        self.judged.remove(&id);
        self.marks.remove(&id);
        self.programs.remove(&id);
        self.profiles.remove(&id);
        self.extras.remove(&id);
        self.inferred.remove(&id);
        self.since.remove(&id);
        self.fronts.remove(&id);
        self.gone.remove(&id);
        self.folders.remove(&id);
        self.workspaces.remove(&id);
        self.tokens.remove(&id);
        self.resumes.remove(&id);
        self.away.remove(&id);
        self.untold.remove(&id);
        self.unsaid.remove(&id);
        self.called.remove(&id);
        self.chat_called.remove(&id);
        self.names.remove(&id);
        self.questions.clear(id);
    }

    /// The agent in Terminal `id` was put to sleep: all its programs told of
    /// themselves is over, and nobody signs with their secret any more. Its
    /// place, its name and what the user has not read of it stay.
    pub fn sleeps(&mut self, id: u32) {
        self.inferred.remove(&id);
        self.fronts.remove(&id);
        self.gone.remove(&id);
        self.tokens.remove(&id);
        self.resumes.remove(&id);
        self.away.remove(&id);
        self.untold.remove(&id);
        self.unsaid.remove(&id);
        let resumes = &self.resumes;
        self.served.retain(|pid| resumes.values().any(|by| by.contains_key(pid)));
    }

    pub fn new_questions(&mut self, id: u32, already_reported: bool) {
        self.unseen.insert(id);
        if !already_reported {
            *self.marks.entry(id).or_default() += 1;
        }
    }

    pub fn questions_ended(&mut self, id: u32) {
        if !matches!(self.judged.get(&id), Some(vt::Status::Blocked | vt::Status::Done | vt::Status::Error)) {
            self.unseen.remove(&id);
        }
    }

    /// Judges a Terminal's Status, `None` for a program that is no Agent: a
    /// change into Blocked, Done or error marks it unseen, and counts; any
    /// other change unmarks it. Returns whether anything changed.
    pub fn judge(&mut self, id: u32, status: Option<vt::Status>) -> bool {
        self.judge_record(id, status, None)
    }

    /// What was judged of it last.
    pub fn judged(&self, id: u32) -> Option<vt::Status> {
        self.judged.get(&id).copied()
    }

    pub fn judge_record(&mut self, id: u32, status: Option<vt::Status>, kind: Option<vt::Kind>) -> bool {
        if self.judged.get(&id).copied() == status {
            return false;
        }
        match status {
            Some(status) => self.judged.insert(id, status),
            None => self.judged.remove(&id),
        };
        if matches!(status, Some(vt::Status::Blocked | vt::Status::Done | vt::Status::Error)) {
            self.unseen.insert(id);
            let repeated = status == Some(vt::Status::Blocked) && kind == Some(vt::Kind::Question) && self.questions.count(id) != 0;
            if !repeated { *self.marks.entry(id).or_default() += 1; }
        } else if self.questions.count(id) == 0 {
            self.unseen.remove(&id);
        }
        true
    }

    /// An Agent is done again where it was before: it is marked unseen, and
    /// does not count. Returns whether anything changed.
    pub fn done_again(&mut self, id: u32) -> bool {
        self.unseen.insert(id);
        self.judged.insert(id, vt::Status::Done) != Some(vt::Status::Done)
    }

    /// Makes the layout hold exactly these Terminals: those it does not
    /// know become Tabs at the end, in the order given; those it knows that
    /// are gone leave it.
    pub fn reconcile(&mut self, held: &[u32]) {
        let mut named = self.terminals();
        named.extend(self.pinned.iter().chain(&self.unseen).chain(self.judged.keys()).chain(self.marks.keys()));
        named.extend(self.programs.keys().chain(self.inferred.keys()).chain(self.focus.as_ref()));
        named.extend(self.fronts.keys().chain(&self.gone).chain(self.folders.keys()));
        named.extend(self.tokens.keys().chain(self.resumes.keys()));
        named.extend(self.names.keys().chain(self.workspaces.keys()).chain(self.since.keys()).chain(self.profiles.keys()));
        for gone in named.into_iter().filter(|id| !held.contains(id)) {
            self.remove(gone);
        }
        for &id in held {
            if !self.contains(id) {
                self.add(id);
            }
        }
    }

    /// A program that reports no Status asked for attention: its Agent
    /// waits for the user, as far as anyone can tell, for what it asked.
    /// Each time marks it unseen and counts, unless it already waited
    /// unseen for the same. Returns whether anything changed.
    pub fn infer_waiting(&mut self, id: u32, asked: String) -> bool {
        let waiting = (vt::Status::Blocked, asked);
        if self.unseen.contains(&id) && self.inferred.get(&id) == Some(&waiting) {
            return false;
        }
        self.inferred.insert(id, waiting);
        self.unseen.insert(id);
        *self.marks.entry(id).or_default() += 1;
        true
    }

    /// Someone wrote to an Agent guessed to wait: it is idle, for nothing
    /// tells whether it works. Returns whether anything changed.
    pub fn infer_answered(&mut self, id: u32) -> bool {
        match self.inferred.get_mut(&id) {
            Some(inferred) if inferred.0 == vt::Status::Blocked => {
                *inferred = (vt::Status::Idle, String::new());
                if self.questions.count(id) == 0 { self.unseen.remove(&id); }
                true
            }
            _ => false,
        }
    }

    /// The Agent reports its Status itself: nothing is guessed of it any
    /// more. Returns whether anything changed.
    pub fn uninfer(&mut self, id: u32) -> bool {
        self.inferred.remove(&id).is_some()
    }

    /// The program a guess was made of is gone, and nothing waits for the
    /// user any more. Returns whether anything changed.
    pub fn guess_over(&mut self, id: u32) -> bool {
        let Some((status, _)) = self.inferred.remove(&id) else { return false };
        if status == vt::Status::Blocked && self.questions.count(id) == 0 {
            self.unseen.remove(&id);
        }
        true
    }

    /// The Status guessed for an Agent, and what it asked for.
    pub fn inferred(&self, id: u32) -> Option<(vt::Status, &str)> {
        self.inferred.get(&id).map(|(status, asked)| (*status, asked.as_str()))
    }

    /// Notes what goes on in Terminal `id` at second `now`, `None` where
    /// there is no Agent. Returns whether that is news.
    pub fn stamp(&mut self, id: u32, phase: Option<Phase>, now: u64) -> bool {
        if self.since.get(&id).map(|&(phase, _)| phase) == phase {
            return false;
        }
        match phase {
            Some(phase) => self.since.insert(id, (phase, now)),
            None => self.since.remove(&id),
        };
        true
    }

    /// How the agent in Terminal `id` stands, where it is at rest.
    pub fn stands(&self, id: u32) -> Option<Stood> {
        let &(phase, since) = self.since.get(&id).filter(|(phase, _)| matches!(phase, Phase::Rests | Phase::Failed))?;
        Some(Stood { phase, since, came_to: self.came_to(id), unseen: self.unseen(id) })
    }

    /// It stands so here, as it did where that was asked.
    pub fn stand(&mut self, id: u32, Stood { phase, since, came_to, unseen }: Stood) {
        self.since.insert(id, (phase, since));
        self.came_to_before(id, came_to);
        if unseen {
            self.waits_on(id);
        }
    }

    /// What the agent in Terminal `id` came to, if it was told of that last: it
    /// waited for the user as news.
    pub fn came_to(&self, id: u32) -> Option<vt::Status> {
        self.judged(id).filter(|status| matches!(status, vt::Status::Done | vt::Status::Error))
    }

    /// It had come to that before, and it is no news. Returns whether anything
    /// changed.
    pub fn came_to_before(&mut self, id: u32, came_to: Option<vt::Status>) -> bool {
        came_to.is_some_and(|status| self.judged.insert(id, status) != Some(status))
    }

    /// Whether an Agent of any Terminal works, as the list shows it.
    pub fn works(&self) -> bool {
        self.since.values().any(|&(phase, _)| phase == Phase::Works)
    }

    /// Whether it is known what went on in Terminal `id` before.
    pub fn stamped(&self, id: u32) -> bool {
        self.since.contains_key(&id)
    }

    /// How many times an Agent came to need the user.
    /// The Agent in Terminal `id` came to need the user again while its
    /// Status stayed as it was: a conversation its plan stopped, which
    /// could not go on at the reset (0.29). It waits unseen, and counts.
    pub fn needs_again(&mut self, id: u32) {
        if self.contains(id) {
            self.unseen.insert(id);
            *self.marks.entry(id).or_default() += 1;
        }
    }

    pub fn marks(&self, id: u32) -> u64 {
        self.marks.get(&id).copied().unwrap_or(0)
    }

    /// Names Terminal `id` as the user asks, in place of its title; an
    /// empty name, or blanks alone, gives the title back. A name is one
    /// line of text: no control character, and no blanks at its ends.
    pub fn rename(&mut self, id: u32, name: &str) -> Result<(), String> {
        if !self.contains(id) {
            return Err(format!("no terminal {id}"));
        }
        let name = name.trim();
        if name.chars().any(char::is_control) {
            return Err("a name is one line of text, with no control characters".into());
        }
        if name.chars().count() > NAME_MAX {
            return Err(format!("a name has at most {NAME_MAX} characters"));
        }
        match name.is_empty() {
            true => self.names.remove(&id),
            false => self.names.insert(id, name.to_owned()),
        };
        Ok(())
    }

    /// The name the user gave Terminal `id`; empty if none.
    pub fn name(&self, id: u32) -> &str {
        self.names.get(&id).map_or("", String::as_str)
    }

    pub fn set_program(&mut self, id: u32, program: String) {
        self.programs.insert(id, program);
    }

    /// Notes the profile Terminal `id`'s agent was started through, and
    /// the arguments that start was given of its own.
    pub fn set_profile(&mut self, id: u32, profile: String, extras: String) {
        self.profiles.insert(id, profile);
        if extras.is_empty() {
            self.extras.remove(&id);
        } else {
            self.extras.insert(id, extras);
        }
    }

    /// The arguments the start of Terminal `id`'s agent was given of its
    /// own; empty if none.
    pub fn extras(&self, id: u32) -> &str {
        self.extras.get(&id).map_or("", String::as_str)
    }

    /// The profile Terminal `id`'s agent was started through; empty if none.
    pub fn profile(&self, id: u32) -> &str {
        self.profiles.get(&id).map_or("", String::as_str)
    }

    /// Each Terminal whose program reported that it is a chat, with the
    /// chat.
    pub fn chats(&self) -> Vec<(u32, String)> {
        self.chats_by().into_iter().map(|(id, chat, _)| (id, chat)).collect()
    }

    /// The same, each with the process of the chat.
    pub fn chats_by(&self) -> Vec<(u32, String, i32)> {
        let chat = |by: &BTreeMap<i32, Resume>| by.iter().find_map(|(&pid, r)| Some((crate::chat::opened_by(&r.argv)?.to_owned(), pid)));
        self.resumes.iter().filter_map(|(&id, by)| chat(by).map(|(chat, pid)| (id, chat, pid))).collect()
    }

    /// The conversation Terminal `id` shows in an agent's own program. The
    /// one its programs told of, or, once Claude Code left that to the
    /// background, the one shown from there: none while it isn't known
    /// which.
    pub fn conversation(&self, id: u32) -> Option<Conversation> {
        let shows = |agent, shown: &Untold| Conversation { agent, pid: shown.pid, session: shown.session.clone(), folder: Some(shown.folder.clone()).filter(|folder| !folder.is_empty()) };
        let Some(told) = self.told(id) else {
            let codex = self.untold.get(&id).map(|shown| shows("codex", shown));
            return codex.or_else(|| self.unsaid.get(&id).map(|shown| shows("pi", shown)));
        };
        match self.away.get(&id).filter(|away| away.from == told.pid) {
            Some(away) => away.shows.as_ref().map(|shown| shows(told.agent, shown)),
            None => Some(told),
        }
    }

    /// What the conversation Terminal `id` shows goes by, wherever it is
    /// known by a name: its session, but for one that its Claude Code left to
    /// the background, which has another there and is the same for whoever
    /// has it open (0.49).
    fn known_as(&self, id: u32) -> Option<String> {
        let own = || {
            let told = self.told(id)?;
            self.away.get(&id).filter(|away| away.from == told.pid && away.own && away.shows.is_some())?;
            Some(told.session)
        };
        own().or_else(|| self.conversation(id).map(|shown| shown.session))
    }

    /// The conversation the programs in Terminal `id` told of, the nearest to
    /// the Terminal's own of those this user's: Claude Code's, whose
    /// transcript is read, or Codex's or Antigravity's, joined at the server
    /// it speaks with.
    fn told(&self, id: u32) -> Option<Conversation> {
        self.resumes_by(id)
            .filter(|(_, r)| r.uid == crate::sys::uid())
            .filter_map(|(pid, r)| {
                // A Pi started with words of its own is read all the same.
                let argv = crate::resume::trusted(&r.argv).or_else(|| crate::chat::pi_told(pid, &r.argv).map(|id| vec!["pi".into(), "--session".into(), id.into()]))?;
                let (agent, session) = match argv.as_slice() {
                    [agent, how, session] if agent == "claude" && how == "--resume" => ("claude", session),
                    [agent, how, session] if agent == "codex" && how == "resume" && self.served.contains(&pid) => ("codex", session),
                    [agent, how, session] if agent == "agy" && how == "--conversation" && self.served.contains(&pid) => ("antigravity", session),
                    // Its file is read as it grows.
                    [agent, how, session, ..] if agent == "pi" && how == "--session" => ("pi", session),
                    _ => return None,
                };
                let folder = [&r.cwd, &r.folder].into_iter().find(|f| !f.is_empty()).cloned();
                Some((r.depth, Conversation { agent, pid, session: session.clone(), folder }))
            })
            .min_by_key(|(depth, _)| *depth)
            .map(|(_, told)| told)
    }

    /// The processes of agents whose conversation is joined at a server, if
    /// there is one: with how each is resumed.
    pub fn joinable(&self) -> Vec<(i32, Vec<String>)> {
        let joined = |r: &Resume| crate::codex::resumes(&r.argv) || crate::antigravity::resumes(&r.argv).is_some();
        self.resumes.values().flatten().filter(|(_, r)| joined(r)).map(|(&pid, r)| (pid, r.argv.clone())).collect()
    }

    /// Whether the agent in process `pid` speaks with a server that others
    /// can join.
    pub fn serves(&mut self, pid: i32, server: bool) {
        if server {
            self.served.insert(pid);
        } else {
            self.served.remove(&pid);
            self.untold.retain(|_, shown| shown.pid != pid);
        }
    }

    /// The Codex in Terminal `id`, which does not tell, shows this.
    pub fn show_untold(&mut self, id: u32, shows: Option<Untold>) {
        match shows {
            Some(shows) => drop(self.untold.insert(id, shows)),
            None => drop(self.untold.remove(&id)),
        }
    }

    /// The Pi in Terminal `id` shows this now, or does in a moment: it takes
    /// back the one it told of first. Until it tells for itself, or ends.
    pub fn show_unsaid(&mut self, id: u32, shows: Untold) {
        if self.told(id).is_none_or(|told| told.pid != shows.pid || told.session != shows.session) {
            self.unsaid.insert(id, shows);
        }
    }

    /// Keeps what the conversation is called that the Antigravity in Terminal
    /// `id` shows, empty for none; whether that is news.
    pub fn call(&mut self, id: u32, title: &str) -> bool {
        let news = self.called(id) != title;
        if news {
            self.called.insert(id, title.to_owned());
        }
        news
    }

    /// Keeps what the chat in Terminal `id` calls its conversation, where
    /// its title names one; whether that is news.
    pub fn chat_call(&mut self, id: u32, title: &str) -> bool {
        let news = !title.is_empty() && self.chat_called(id) != title;
        if news {
            self.chat_called.insert(id, title.to_owned());
        }
        news
    }

    /// What the chat in Terminal `id` last called its conversation.
    pub fn chat_called(&self, id: u32) -> &str {
        self.chat_called.get(&id).map_or("", String::as_str)
    }

    /// What the conversation is called that the Antigravity in Terminal `id`
    /// shows; empty if it has no name.
    pub fn called(&self, id: u32) -> &str {
        self.called.get(&id).map_or("", String::as_str)
    }

    /// The process that told of Terminal `id`'s Claude Code conversation,
    /// and whether it shows that one still.
    pub fn teller(&self, id: u32) -> Option<(i32, bool)> {
        let told = self.told(id).filter(|told| told.agent == "claude")?;
        Some((told.pid, self.away.get(&id).is_none_or(|away| away.from != told.pid)))
    }

    /// The process of the conversation from the background that Terminal `id`
    /// shows, or goes back to from the list.
    pub fn shown_from_background(&self, id: u32) -> Option<i32> {
        let away = self.away.get(&id)?;
        away.shows.as_ref().map(|shown| shown.pid).filter(|pid| *pid != away.from)
    }

    /// Whether Claude Code's list of sessions stands in Terminal `id`, or
    /// what it shows after it is not known yet: it is not there to be typed
    /// to.
    pub fn listed(&self, id: u32) -> bool {
        self.away.get(&id).is_some_and(|away| away.listed)
    }

    /// Claude Code in Terminal `id` shows its own conversation no longer, but
    /// `shows`, or it isn't known what. `own`: that is its own, which goes on
    /// in the background.
    pub fn leave(&mut self, id: u32, shows: Option<Untold>, own: bool) {
        if let Some((from, _)) = self.teller(id) {
            self.away.insert(id, Away { from, shows, listed: false, own, anothers: None });
        }
    }

    /// Claude Code in Terminal `id` shows a conversation that is another
    /// Terminal's. Its own, called `name`, is `shows` as long as that runs in
    /// the background: the Terminal goes back to it before anything is typed
    /// there for it.
    pub fn show_anothers(&mut self, id: u32, shows: Option<Untold>, name: String) {
        let own = shows.is_some();
        self.list(id, shows, own);
        if let Some(away) = self.away.get_mut(&id) {
            away.anothers = Some(name);
        }
    }

    /// Whether Terminal `id` shows the conversation of another Terminal, and
    /// then what its own is called, empty where that is not known.
    pub fn anothers(&self, id: u32) -> Option<&str> {
        self.away.get(&id)?.anothers.as_deref()
    }

    /// The same with its list of sessions in front, from which it goes back
    /// to `shows`.
    pub fn list(&mut self, id: u32, shows: Option<Untold>, own: bool) {
        self.leave(id, shows, own);
        if let Some(away) = self.away.get_mut(&id) {
            away.listed = true;
        }
    }

    /// Claude Code in Terminal `id` took back its Status: it ends, is
    /// suspended, or shows its list. What it showed is what it goes back to,
    /// until that is known.
    pub fn listing(&mut self, id: u32) {
        let Some(told) = self.told(id).filter(|told| told.agent == "claude") else { return };
        match self.away.get_mut(&id).filter(|away| away.from == told.pid) {
            Some(away) => (away.listed, away.anothers) = (true, None),
            None => {
                let own = Untold { pid: told.pid, session: told.session, folder: told.folder.unwrap_or_default() };
                self.away.insert(id, Away { from: told.pid, shows: Some(own), listed: true, own: true, anothers: None });
            }
        }
    }

    /// Claude Code in Terminal `id` shows its own conversation again.
    pub fn come_back(&mut self, id: u32) {
        self.away.remove(&id);
    }

    /// Each Terminal whose conversation can be followed as a chat, with the
    /// conversation's session: the one it shows, in a Terminal that holds no
    /// chat. Never a Helper's: its record is what is shown of it, whatever
    /// its program tells.
    pub fn talks(&self) -> Vec<(u32, String)> {
        let chats = self.chats();
        let ids: BTreeSet<u32> = self.resumes.keys().chain(self.untold.keys()).copied().collect();
        let free = ids.into_iter().filter(|id| self.consultations.latest(*id).is_none() && !chats.iter().any(|(chat, _)| chat == id));
        free.filter_map(|id| Some((id, self.known_as(id)?))).collect()
    }

    /// Each Terminal's conversation in an agent's own program, with its
    /// agent and the process it goes on in: the one it shows, and any its
    /// programs told of, a Codex's or an Antigravity's no server shows too, so
    /// that none is started a second time.
    pub fn held(&self) -> Vec<(u32, &'static str, String, i32)> {
        let ids: BTreeSet<u32> = self.resumes.keys().chain(self.untold.keys()).copied().collect();
        let mut held = Vec::new();
        for id in ids {
            let shown = self.conversation(id).map(|shown| (shown.agent, shown.session, shown.pid));
            let told = self.resumes_by(id).filter(|(_, r)| r.uid == crate::sys::uid()).filter_map(|(pid, r)| {
                let argv = crate::resume::trusted(&r.argv).or_else(|| crate::chat::pi_told(pid, &r.argv).map(|id| vec!["pi".into(), "--session".into(), id.into()]))?;
                match argv.as_slice() {
                    [agent, how, session] if agent == "claude" && how == "--resume" => Some(("claude", session.clone(), pid)),
                    [agent, how, session, ..] if agent == "codex" && how == "resume" => Some(("codex", session.clone(), pid)),
                    [agent, how, session] if agent == "agy" && how == "--conversation" => Some(("antigravity", session.clone(), pid)),
                    [agent, how, session, ..] if agent == "pi" && how == "--session" => Some(("pi", session.clone(), pid)),
                    _ => None,
                }
            });
            for (agent, session, pid) in shown.into_iter().chain(told) {
                if !held.iter().any(|(at, a, s, _)| *at == id && *a == agent && *s == session) {
                    held.push((id, agent, session, pid));
                }
            }
        }
        held
    }

    /// The program a Terminal was opened to run; empty if not known.
    pub fn program(&self, id: u32) -> &str {
        self.programs.get(&id).map_or("", String::as_str)
    }

    /// What the Sidebar shows.
    pub fn sidebar(&self) -> Sidebar {
        Sidebar {
            rows: self.shown().into_iter().cloned().collect(),
            pinned: self.pinned.iter().copied().collect(),
            unseen: self.unseen.iter().copied().collect(),
            helpers: self.helpers.clone(),
            focus: self.focus,
            inbox_revision: self.consultations.revision(),
            projects_revision: 0,
            chats: self.chats(),
            talks: self.talks(),
            since: self.since.iter().filter(|(_, (_, since))| *since > 0).map(|(&id, &(_, since))| (id, since)).collect(),
            profiles: self.profiles.iter().filter(|(_, profile)| profile.contains('@')).map(|(&id, profile)| (id, profile.clone())).collect(),
            clock: 0,
            awake: false,
            awake_as: 0,
            workspaces: self.workspaces.iter().map(|(&id, workspace)| (id, workspace.clone())).collect(),
            list: Default::default(),
            notices: (0, 0),
            plans: Vec::new(),
            helper_chats: Vec::new(),
            asleep: Vec::new(),
            updates: String::new(),
            wrote: Vec::new(),
            tells_wrote: false,
            said: None,
        }
    }

    fn pinned_roots(&self) -> Vec<u32> {
        self.pinned.iter().map(|&id| self.helpers.root(id)).collect()
    }

    /// The Sidebar's rows as it shows them: pinned ones first.
    pub fn shown(&self) -> Vec<&Node> {
        let roots = self.pinned_roots();
        let pinned = |row: &&Node| roots.iter().any(|&id| row.contains(id));
        self.rows.iter().filter(pinned).chain(self.rows.iter().filter(|row| !pinned(row))).collect()
    }

    fn check(&self, id: u32) -> Result<(), String> {
        if self.contains(id) { Ok(()) } else { Err(format!("no terminal {id}")) }
    }

    fn detach(&mut self, id: u32) {
        if self.helpers.detach(id) {
            return;
        }
        self.rows = std::mem::take(&mut self.rows).into_iter().filter_map(|row| row.without(id)).collect();
    }

    fn insert(&mut self, id: u32, target: u32, side: Side) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.contains(target)) {
            let taken = std::mem::replace(row, Node::Terminal(target));
            *row = taken.beside(target, id, side).normalized();
        }
    }

    /// Stay in the Split or a surviving Helper branch first. For a lone
    /// Tab, prefer the nearest of its strip, then of its project. Ties go
    /// forward.
    fn neighbor(&self, id: u32) -> Option<u32> {
        let far = |t: u32, workspace: Option<&String>| {
            let Some(of) = workspace else { return 0 };
            let Some(other) = self.workspaces.get(&t) else { return 2 };
            match (self.stands.get(of), self.stands.get(other)) {
                _ if of == other => 0,
                (Some(a), Some(b)) if !a.project.is_empty() && a.project == b.project => u8::from(a.folder != b.folder),
                _ => 2,
            }
        };
        let near = |list: Vec<u32>, workspace: Option<&String>| {
            let at = list.iter().position(|&t| t == id)?;
            list.into_iter().enumerate()
                .filter(|(_, t)| *t != id)
                .min_by_key(|(i, t)| (far(*t, workspace), i.abs_diff(at), *i < at))
                .map(|(_, t)| t)
        };
        let split = self.rows.iter().find(|row| row.contains(id) && !matches!(row, Node::Terminal(_)));
        split
            .and_then(|split| {
                let mut panes = Vec::new();
                split.terminals(&mut panes);
                near(panes, None)
            })
            .or_else(|| self.helpers.children(id).first().copied())
            .or_else(|| near(self.roots(), self.workspaces.get(&id)))
    }

    /// Remembers what runs in front of a Terminal's shell, `None` for the
    /// shell itself. Returns whether anything changed.
    pub fn set_front(&mut self, id: u32, front: Option<i32>) -> bool {
        match front {
            Some(front) => self.fronts.insert(id, front) != Some(front),
            None => self.fronts.remove(&id).is_some(),
        }
    }

    /// The process group last seen in front of a Terminal's shell.
    pub fn front(&self, id: u32) -> Option<i32> {
        self.fronts.get(&id).copied()
    }

    /// What the agent in Terminal `id` came to waits to be looked at still,
    /// as before the computer restarted.
    pub fn waits_on(&mut self, id: u32) {
        if self.contains(id) {
            self.unseen.insert(id);
        }
    }

    /// Whether a Terminal waits to be looked at.
    pub fn unseen(&self, id: u32) -> bool {
        self.unseen.contains(&id)
    }

    /// Whether a Terminal's records are what a program found gone left.
    pub fn gone(&self, id: u32) -> bool {
        self.gone.contains(&id)
    }

    pub fn all_gone(&self) -> impl Iterator<Item = u32> {
        self.gone.iter().copied()
    }

    /// Returns whether anything changed.
    pub fn set_gone(&mut self, id: u32, gone: bool) -> bool {
        if gone { self.gone.insert(id) } else { self.gone.remove(&id) }
    }

    /// Remembers the folder a Terminal's program works in, a path from the
    /// root. Returns whether anything changed.
    pub fn set_folder(&mut self, id: u32, folder: String) -> bool {
        if !folder.starts_with('/') || self.folders.get(&id) == Some(&folder) {
            return false;
        }
        self.folders.insert(id, folder);
        true
    }

    /// The folder a Terminal's program was last seen working in.
    pub fn folder(&self, id: u32) -> Option<&str> {
        self.folders.get(&id).map(String::as_str)
    }

    /// What comes back after a reboot: where every Terminal sits, which are
    /// pinned, the one the user looks at, the folder of each, its name, and
    /// how its programs may be resumed. No secret.
    pub fn restorable(&self) -> Layout {
        let (rows, pinned, focus, folders, names) = (self.rows.clone(), self.pinned.clone(), self.focus, self.folders.clone(), self.names.clone());
        let profiles = self.profiles.clone();
        let resumes = self
            .resumes
            .iter()
            .map(|(&id, by)| (id, by.iter().filter(|(_, r)| !r.argv.is_empty()).map(|(&pid, r)| (pid, r.clone())).collect::<BTreeMap<_, _>>()))
            .filter(|(_, by)| !by.is_empty())
            .collect();
        let mut saved = Layout {
            rows, pinned, focus, folders, workspaces: self.workspaces.clone(), resumes, names, profiles, extras: self.extras.clone(),
            helpers: self.helpers.clone(), ..Layout::default()
        };
        // The Ask of a bot from before 0.17, which is still open. Reopening
        // its named Tab as a shell would interpret a reply as a command.
        for turn in self.consultations.all() {
            if turn.question.parent == 0 && saved.contains(turn.terminal) {
                saved.remove(turn.terminal);
            }
        }
        saved
    }

    pub fn set_token(&mut self, id: u32, token: String) {
        self.tokens.insert(id, Secret(token));
    }

    /// The secret of Terminal `id`'s programs, if it has one.
    pub fn token(&self, id: u32) -> Option<&str> {
        self.tokens.get(&id).map(|token| token.0.as_str())
    }

    /// What process `pid` last told of how to resume it in Terminal `id`.
    pub fn resume(&self, id: u32, pid: i32) -> Option<&Resume> {
        self.resumes.get(&id)?.get(&pid)
    }

    pub fn set_resume(&mut self, id: u32, pid: i32, resume: Resume) {
        if !resume.argv.is_empty() && self.unsaid.get(&id).is_some_and(|shown| shown.pid == pid) {
            self.unsaid.remove(&id);
        }
        self.resumes.entry(id).or_default().insert(pid, resume);
    }

    /// How the programs in Terminal `id` said they may be resumed, each by
    /// the process that said it.
    pub fn resumes_by(&self, id: u32) -> impl Iterator<Item = (i32, &Resume)> {
        self.resumes.get(&id).into_iter().flat_map(|by| by.iter().map(|(&pid, r)| (pid, r)))
    }

    /// Where Terminal `id`'s row is in the Sidebar, from 1.
    pub fn place(&self, id: u32) -> Option<usize> {
        self.rows.iter().position(|row| row.contains(id)).map(|at| at + 1)
    }

    /// How the programs in Terminal `id` said they may be resumed.
    pub fn resumes(&self, id: u32) -> impl Iterator<Item = &Resume> {
        self.resumes.get(&id).into_iter().flat_map(BTreeMap::values)
    }

    /// Every process that told of how to resume it, with when it started.
    pub fn resume_owners(&self) -> BTreeSet<(i32, u64)> {
        self.resumes.values().flat_map(|by| by.iter().map(|(&pid, r)| (pid, r.started))).collect()
    }

    /// Forgets what process `pid` told wherever `gone` says it is of a
    /// process that is gone. Returns whether anything changed.
    pub fn forget_resumes(&mut self, pid: i32, gone: impl Fn(&Resume) -> bool) -> bool {
        let mut changed = false;
        for by in self.resumes.values_mut() {
            if by.get(&pid).is_some_and(&gone) {
                by.remove(&pid);
                changed = true;
            }
        }
        self.resumes.retain(|_, by| !by.is_empty());
        self.served.retain(|pid| self.resumes.values().any(|by| by.contains_key(pid)));
        self.away.retain(|id, away| self.resumes.get(id).is_some_and(|by| by.contains_key(&away.from)));
        self.unsaid.retain(|id, shown| self.resumes.get(id).is_some_and(|by| by.contains_key(&shown.pid)));
        changed
    }

    /// Takes back every command process `pid` told of, keeping when it
    /// told it. Returns whether anything changed.
    pub fn void_resumes(&mut self, pid: i32) -> bool {
        let mut changed = false;
        for r in self.resumes.values_mut().filter_map(|by| by.get_mut(&pid)) {
            changed |= !r.argv.is_empty();
            r.argv.clear();
        }
        changed
    }

    /// Puts Terminals just opened where those of `saved` sat, `opened`
    /// giving the Terminal opened for each: one that could not open leaves
    /// it. They come after every row there is, and the user looks at the
    /// one they looked at.
    pub fn restore(&mut self, mut saved: Layout, opened: &BTreeMap<u32, u32>) {
        for id in saved.terminals() {
            if !opened.contains_key(&id) {
                saved.remove(id);
            }
        }
        for &id in opened.values() {
            self.detach(id);
        }
        self.rows.extend(saved.rows.into_iter().map(|row| row.renumbered(opened)));
        for (child, parent) in saved.helpers.parents {
            self.helpers.add(opened[&child], opened[&parent]);
        }
        self.pinned.extend(saved.pinned.iter().filter_map(|id| opened.get(id)));
        self.names.extend(saved.names.into_iter().filter_map(|(id, name)| Some((*opened.get(&id)?, name))));
        if let Some(&focus) = saved.focus.and_then(|id| opened.get(&id)) {
            self.focus = Some(focus);
        }
    }

    /// Takes in the Terminals `ids` of `other`, which this one lacks, with all
    /// that comes back of each after a reboot. They come after every row there
    /// is, and the user looks at what they looked at.
    pub fn take_over(&mut self, other: &Layout, ids: &BTreeSet<u32>) {
        fn those<T: Clone>(all: &BTreeMap<u32, T>, ids: &BTreeSet<u32>) -> Vec<(u32, T)> {
            all.iter().filter(|(id, _)| ids.contains(id)).map(|(id, of)| (*id, of.clone())).collect()
        }
        let focus = self.focus;
        self.restore(other.clone(), &ids.iter().map(|id| (*id, *id)).collect());
        self.focus = focus;
        self.unseen.extend(other.unseen.intersection(ids));
        self.judged.extend(those(&other.judged, ids));
        self.folders.extend(those(&other.folders, ids));
        self.workspaces.extend(those(&other.workspaces, ids));
        self.resumes.extend(those(&other.resumes, ids));
        self.since.extend(those(&other.since, ids));
        self.profiles.extend(those(&other.profiles, ids));
        self.extras.extend(those(&other.extras, ids));
    }

    /// Whether anything is known of Terminal `id` by which a person knows it
    /// again: more than that there was one.
    pub fn tells_of(&self, id: u32) -> bool {
        self.names.contains_key(&id) || self.folders.contains_key(&id) || self.workspaces.contains_key(&id) || self.resumes.contains_key(&id)
    }

    /// The layout as bytes, for the Keeper to hold and the App to read.
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        let version = if self.questions.has_words() { VERSION } else if !self.profiles.is_empty() { 15 } else if !self.since.is_empty() { 14 } else if !self.workspaces.is_empty() { 13 } else if !self.launches.is_empty() { 12 }
            else if !self.questions.is_empty() { 11 } else if self.consultations.all().is_empty() { 8 } else { 9 };
        w.tag(version);
        self.helpers.write_rows(&self.rows, &mut w);
        let ids = |w: &mut Writer, ids: &BTreeSet<u32>| {
            w.u32(ids.len() as u32);
            for &id in ids {
                w.u32(id);
            }
        };
        ids(&mut w, &self.pinned);
        ids(&mut w, &self.unseen);
        self.helpers.write(&mut w);
        w.u32(self.judged.len() as u32);
        for (&id, &status) in &self.judged {
            w.u32(id).u32(status as u32);
        }
        w.u32(self.focus.map_or(0, |id| id.wrapping_add(1)));
        w.u32(self.marks.len() as u32);
        for (&id, &marks) in &self.marks {
            w.u32(id).u64(marks);
        }
        w.u32(self.programs.len() as u32);
        for (&id, program) in &self.programs {
            w.u32(id).str(program);
        }
        w.u32(self.inferred.len() as u32);
        for (&id, (status, asked)) in &self.inferred {
            w.u32(id).u32(*status as u32).str(asked);
        }
        w.u32(self.fronts.len() as u32);
        for (&id, &front) in &self.fronts {
            w.u32(id).u32(front as u32);
        }
        ids(&mut w, &self.gone);
        w.u32(self.folders.len() as u32);
        for (&id, folder) in &self.folders {
            w.u32(id).str(folder);
        }
        w.u32(self.tokens.len() as u32);
        for (&id, token) in &self.tokens {
            w.u32(id).str(&token.0);
        }
        w.u32(self.resumes.len() as u32);
        for (&id, by) in &self.resumes {
            w.u32(id).u32(by.len() as u32);
            for (&pid, r) in by {
                w.u32(pid as u32).u64(r.started).u32(r.depth).u32(r.uid).u64(r.time).strs(&r.argv).str(&r.cwd).str(&r.folder);
            }
        }
        w.u32(self.names.len() as u32);
        for (&id, name) in &self.names {
            w.u32(id).str(name);
        }
        if version >= 9 {
            self.consultations.write(&mut w);
        }
        if version >= 10 {
            self.questions.write(&mut w);
        }
        if version >= 12 {
            self.launches.write(&mut w);
        }
        if version >= 13 {
            w.u32(self.workspaces.len() as u32);
            for (&id, workspace) in &self.workspaces {
                w.u32(id).str(workspace);
            }
        }
        if version >= 14 {
            w.u32(self.since.len() as u32);
            for (&id, &(phase, since)) in &self.since {
                w.u32(id).u32(phase as u32).u64(since);
            }
        }
        if version >= 15 {
            w.u32(self.profiles.len() as u32);
            for (&id, profile) in &self.profiles {
                w.u32(id).str(profile).str(self.extras(id));
            }
        }
        if version >= 16 {
            self.questions.write_words(&mut w);
        }
        w.finish()
    }

    /// A layout from its bytes, as far as they read; `None` if they are none.
    pub fn decode(bytes: &[u8]) -> Option<Layout> {
        Some(Layout::read(bytes)?.0)
    }

    /// The same, and whether nothing was left out. These bytes are all there is
    /// of a person's tabs, so nothing in them costs more than itself (ADR-0091):
    /// what one part says and cannot be is left out alone, bytes that end too
    /// early are read up to there, and what a later version has behind is passed
    /// by.
    pub fn read(bytes: &[u8]) -> Option<(Layout, bool)> {
        let len = u32::from_le_bytes(*bytes.first_chunk::<4>()?) as usize;
        let body = &bytes[4..];
        let mut r = Reader(&body[..len.min(body.len())]);
        let version = r.u8().filter(|&version| version > 0)?;
        let (mut layout, mut whole) = (Layout::default(), len == body.len());
        let ended = layout.take_in(&mut r, version.min(VERSION), &mut whole);
        whole &= ended.is_some() && (version > VERSION || r.0.is_empty());
        // Each Terminal sits in one place.
        whole &= layout.each_once();
        Some((layout, whole))
    }

    /// Reads one part after the other into this layout, which is as far as they
    /// read where the bytes end too early: none then. What is left out is told
    /// in `whole`.
    fn take_in(&mut self, r: &mut Reader, version: u8, whole: &mut bool) -> Option<()> {
        let mut budget = r.0.len();
        for _ in 0..r.u32()? {
            self.rows.push(Node::decode(r, 0, &mut budget)?);
        }
        *whole &= self.each_once();
        let ids = |r: &mut Reader| -> Option<BTreeSet<u32>> {
            let n = r.u32()? as usize;
            if n > r.0.len() / 4 {
                return None;
            }
            (0..n).map(|_| r.u32()).collect()
        };
        self.pinned = ids(r)?;
        self.unseen = ids(r)?;
        self.helpers = Helpers::read(r, &mut self.rows, whole)?;
        for _ in 0..r.u32()? {
            let (id, status) = (r.u32()?, status_from(r.u32()?));
            *whole &= status.is_some();
            self.judged.extend(status.map(|status| (id, status)));
        }
        self.focus = r.u32()?.checked_sub(1);
        if version >= 2 {
            for _ in 0..r.u32()? {
                self.marks.insert(r.u32()?, r.u64()?);
            }
        }
        if version >= 3 {
            for _ in 0..r.u32()? {
                self.programs.insert(r.u32()?, r.text()?);
            }
        }
        if version >= 4 {
            for _ in 0..r.u32()? {
                let (id, status, asked) = (r.u32()?, status_from(r.u32()?), r.text()?);
                *whole &= status.is_some();
                self.inferred.extend(status.map(|status| (id, (status, asked))));
            }
        }
        if version >= 5 {
            for _ in 0..r.u32()? {
                self.fronts.insert(r.u32()?, r.u32()? as i32);
            }
            self.gone = ids(r)?;
        }
        if version >= 6 {
            for _ in 0..r.u32()? {
                let (id, folder) = (r.u32()?, r.text()?);
                if folder.starts_with('/') {
                    self.folders.insert(id, folder);
                } else {
                    *whole = false;
                }
            }
        }
        if version >= 7 {
            for _ in 0..r.u32()? {
                let id = r.u32()?;
                self.tokens.insert(id, Secret(r.text()?));
            }
            for _ in 0..r.u32()? {
                let (id, n) = (r.u32()?, r.u32()?);
                for _ in 0..n {
                    let pid = r.u32()? as i32;
                    let (started, depth, uid, time) = (r.u64()?, r.u32()?, r.u32()?, r.u64()?);
                    let resume = Resume { started, depth, uid, time, argv: r.texts()?, cwd: r.text()?, folder: r.text()? };
                    self.resumes.entry(id).or_default().insert(pid, resume);
                }
            }
        }
        if version >= 8 {
            for _ in 0..r.u32()? {
                let (id, said) = (r.u32()?, r.text()?);
                // As one is given: a line, and no longer than any.
                let name: String = said.trim().chars().filter(|c| !c.is_control()).take(NAME_MAX).collect();
                let name = name.trim();
                *whole &= name == said && !name.is_empty();
                if !name.is_empty() {
                    self.names.insert(id, name.to_owned());
                }
            }
        }
        if version >= 9 {
            self.consultations = crate::consult::Book::read(r)?;
        }
        if version >= 10 {
            self.questions = crate::questions::Open::read(r, version >= 11)?;
        }
        if version >= 12 {
            self.launches = crate::launch::Recent::read(r)?;
        }
        if version >= 13 {
            for _ in 0..r.u32()? {
                let (id, workspace) = (r.u32()?, r.text()?);
                if workspace.len() == 32 && workspace.bytes().all(|c| c.is_ascii_hexdigit()) {
                    self.workspaces.insert(id, workspace);
                } else {
                    *whole = false;
                }
            }
        }
        if version >= 14 {
            for _ in 0..r.u32()? {
                let (id, phase, since) = (r.u32()?, r.u32()?, r.u64()?);
                let phase = PHASES.get(phase as usize);
                *whole &= phase.is_some();
                self.since.extend(phase.map(|&phase| (id, (phase, since))));
            }
        }
        if version >= 15 {
            for _ in 0..r.u32()? {
                let (id, profile, extras) = (r.u32()?, r.text()?, r.text()?);
                self.set_profile(id, profile, extras);
            }
        }
        if version >= 16 {
            self.questions.read_words(r)?;
        }
        // Nobody can give one of these with such a letter: the disk has zeros for
        // the end of it.
        let how = self.resumes.values().flat_map(BTreeMap::values).flat_map(|r| r.argv.iter().chain([&r.cwd, &r.folder]));
        *whole &= !self.folders.values().chain(self.profiles.values()).chain(self.extras.values()).chain(how).any(|text| text.contains('\0'));
        Some(())
    }

    /// Leaves each Terminal in the first place it has: whether none had two.
    fn each_once(&mut self) -> bool {
        let mut all = Vec::new();
        self.rows.iter().for_each(|row| row.terminals(&mut all));
        let (had, mut seen) = (all.len(), BTreeSet::new());
        if all.into_iter().all(|id| seen.insert(id)) {
            debug_assert_eq!(had, seen.len());
            return true;
        }
        let seen = std::cell::RefCell::new(BTreeSet::new());
        self.rows = std::mem::take(&mut self.rows).into_iter().filter_map(|row| row.without_where(&|id| !seen.borrow_mut().insert(id))).collect();
        false
    }

    /// What goes on in the agent of Terminal `id`, and since which second:
    /// what brings a row put away back into the list.
    pub fn since_of(&self, id: u32) -> Option<(Phase, u64)> {
        self.since.get(&id).copied()
    }

    /// The tab a Terminal is in: itself, or the first of its openers.
    pub fn tab_of(&self, id: u32) -> u32 {
        self.helpers.root(id)
    }

    /// The Terminal keys go to, as the windows last said.
    pub fn focused(&self) -> Option<u32> {
        self.focus
    }
}

/// Bumped whenever something is added to the encoding, which is only ever
/// done at its end: a Core reads the layouts older versions wrote, and of a
/// later one's what it knows. Version 2 adds the marks,
/// 3 the programs, 4 the guesses, 5 what runs in front of shells, 6 the
/// folders, 7 the secrets and how programs may be resumed, 8 the names,
/// 9 live consultations, 10 active questions and 11 recently closed item
/// digests to ignore replayed hook messages. Version 12 remembers recent
/// agent tab launches across a live upgrade. Version 13 remembers the
/// launch workspace, 14 since when each Agent is as it is, 15 the profile
/// each was started through. Write older encodings when no new data is
/// present.
const VERSION: u8 = 16;

/// The deepest Split there can be: far more than any window shows, and what
/// every window and phone follows.
const DEEPEST: usize = 64;

/// The deepest one that is read: up to 0.61 a command could make them deeper
/// than any reader followed. A bound on the decoder's recursion.
const READABLE: usize = 512;

fn status_from(code: u32) -> Option<vt::Status> {
    use vt::Status::*;
    [Idle, Working, Blocked, Done, Error].into_iter().find(|&s| s as u32 == code)
}

impl Node {
    pub fn contains(&self, id: u32) -> bool {
        match self {
            Node::Terminal(t) => *t == id,
            Node::Row(parts) | Node::Column(parts) => parts.iter().any(|(part, _)| part.contains(id)),
        }
    }

    pub fn terminals(&self, all: &mut Vec<u32>) {
        match self {
            Node::Terminal(t) => all.push(*t),
            Node::Row(parts) | Node::Column(parts) => parts.iter().for_each(|(part, _)| part.terminals(all)),
        }
    }

    /// How many Splits are inside one another here.
    fn depth(&self) -> usize {
        match self {
            Node::Terminal(_) => 0,
            Node::Row(parts) | Node::Column(parts) => 1 + parts.iter().map(|(part, _)| part.depth()).max().unwrap_or(0),
        }
    }

    /// This node with every part of each row and column given the same
    /// share.
    fn balance(&mut self) {
        if let Node::Row(parts) | Node::Column(parts) = self {
            for (part, share) in parts {
                *share = 1;
                part.balance();
            }
        }
    }

    /// This node with each Terminal as `ids` renames it.
    fn renumbered(self, ids: &BTreeMap<u32, u32>) -> Node {
        let parts = |parts: Vec<(Node, u64)>| parts.into_iter().map(|(part, weight)| (part.renumbered(ids), weight)).collect();
        match self {
            Node::Terminal(id) => Node::Terminal(ids.get(&id).copied().unwrap_or(id)),
            Node::Row(row) => Node::Row(parts(row)),
            Node::Column(column) => Node::Column(parts(column)),
        }
    }

    /// This node with `id` gone, if anything is left: the parts beside it
    /// share its space as they shared theirs.
    fn without(self, id: u32) -> Option<Node> {
        self.without_where(&|t| t == id)
    }

    fn without_where(self, omit: &impl Fn(u32) -> bool) -> Option<Node> {
        let (row, parts) = match self {
            Node::Terminal(t) => return (!omit(t)).then_some(self),
            Node::Row(parts) => (true, parts),
            Node::Column(parts) => (false, parts),
        };
        let n = parts.len();
        let mut changed = false;
        let parts: Vec<_> = parts.into_iter().filter_map(|(part, weight)| {
            let kind = std::mem::discriminant(&part);
            let kept = part.without_where(omit)?;
            changed |= kind != std::mem::discriminant(&kept);
            Some((kept, weight))
        }).collect();
        if parts.is_empty() {
            return None;
        }
        changed |= parts.len() != n;
        let node = if row { Node::Row(parts) } else { Node::Column(parts) };
        Some(if changed { node.normalized() } else { node })
    }

    /// This node with `id` on `side` of `target`, taking half its space.
    fn beside(self, target: u32, id: u32, side: Side) -> Node {
        let across = matches!(side, Side::Left | Side::Right);
        let before = matches!(side, Side::Left | Side::Up);
        let pair = |t: Node| {
            let pair = if before { vec![(Node::Terminal(id), 1), (t, 1)] } else { vec![(t, 1), (Node::Terminal(id), 1)] };
            if across { Node::Row(pair) } else { Node::Column(pair) }
        };
        match self {
            Node::Terminal(t) if t == target => pair(self),
            Node::Terminal(_) => self,
            Node::Row(parts) if across => Node::Row(Self::parts_beside(parts, target, id, side, before)),
            Node::Column(parts) if !across => Node::Column(Self::parts_beside(parts, target, id, side, before)),
            Node::Row(parts) => Node::Row(parts.into_iter().map(|(part, w)| (part.beside(target, id, side), w)).collect()),
            Node::Column(parts) => Node::Column(parts.into_iter().map(|(part, w)| (part.beside(target, id, side), w)).collect()),
        }
    }

    /// Parts of the direction `side` runs along: `target`, if it is one of
    /// them, gives half of its weight to `id`.
    fn parts_beside(mut parts: Vec<(Node, u64)>, target: u32, id: u32, side: Side, before: bool) -> Vec<(Node, u64)> {
        let Some(at) = parts.iter().position(|(part, _)| *part == Node::Terminal(target)) else {
            return parts.into_iter().map(|(part, w)| (part.beside(target, id, side), w)).collect();
        };
        if parts[at].1 % 2 == 1 {
            for (_, w) in &mut parts {
                *w = w.saturating_mul(2);
            }
        }
        let half = parts[at].1 / 2;
        parts[at].1 = half;
        parts.insert(if before { at } else { at + 1 }, (Node::Terminal(id), half));
        parts
    }

    /// The same node in its one form: no row or column of one part, none
    /// inside one of its own kind, weights with no common divisor.
    fn normalized(self) -> Node {
        let (row, parts) = match self {
            Node::Terminal(_) => return self,
            Node::Row(parts) => (true, parts),
            Node::Column(parts) => (false, parts),
        };
        let mut flat: Vec<(Node, u64)> = parts.into_iter().map(|(part, w)| (part.normalized(), w.max(1))).collect();
        // A part of the same kind gives its parts its share, in proportion:
        // the others' weights are scaled by its parts' total weight.
        let same = |part: &Node| matches!((row, part), (true, Node::Row(_)) | (false, Node::Column(_)));
        while let Some(at) = flat.iter().position(|(part, _)| same(part)) {
            let (Node::Row(inner) | Node::Column(inner), w) = flat.remove(at) else { unreachable!() };
            let total = inner.iter().fold(0u64, |sum, (_, iw)| sum.saturating_add(*iw));
            for (_, other) in &mut flat {
                *other = other.saturating_mul(total);
            }
            flat.splice(at..at, inner.into_iter().map(|(part, iw)| (part, w.saturating_mul(iw))));
        }
        if flat.len() == 1 {
            return flat.pop().expect("one part").0;
        }
        let divisor = flat.iter().fold(0, |g, (_, w)| gcd(g, *w)).max(1);
        for (_, w) in &mut flat {
            *w /= divisor;
        }
        if row { Node::Row(flat) } else { Node::Column(flat) }
    }

    fn encode(&self, w: &mut Writer) {
        match self {
            Node::Terminal(id) => {
                w.u32(0).u32(*id);
            }
            Node::Row(parts) | Node::Column(parts) => {
                w.u32(if matches!(self, Node::Row(_)) { 1 } else { 2 }).u32(parts.len() as u32);
                for (part, weight) in parts {
                    part.encode(w);
                    w.u64(*weight);
                }
            }
        }
    }

    /// Reads a node no deeper than `READABLE`, spending at least eight bytes
    /// of `budget` on each, so that no count can make it allocate more than
    /// the bytes could describe.
    fn decode(r: &mut Reader, depth: usize, budget: &mut usize) -> Option<Node> {
        *budget = budget.checked_sub(8)?;
        match r.u32()? {
            0 => Some(Node::Terminal(r.u32()?)),
            kind @ (1 | 2) if depth < READABLE => {
                let n = r.u32()? as usize;
                if n < 2 || n > r.0.len() / 16 {
                    return None;
                }
                let parts = (0..n).map(|_| Some((Node::decode(r, depth + 1, budget)?, r.u64()?))).collect::<Option<Vec<_>>>()?;
                Some(if kind == 1 { Node::Row(parts) } else { Node::Column(parts) })
            }
            _ => None,
        }
    }
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

impl fmt::Display for Node {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (name, parts) = match self {
            Node::Terminal(id) => return write!(f, "{id}"),
            Node::Row(parts) => ("row", parts),
            Node::Column(parts) => ("column", parts),
        };
        write!(f, "{name}(")?;
        for (i, (part, weight)) in parts.iter().enumerate() {
            write!(f, "{}{part}:{weight}", if i == 0 { "" } else { "," })?;
        }
        write!(f, ")")
    }
}

/// What the Sidebar shows, as the Core tells it: the rows in the order it
/// shows them, the Pins, the Terminals the user has not looked at, each
/// Helper with its Agent, and the Terminal the Main area shows. Its
/// encoding only ever grows at its end, and a reader leaves unread what it
/// does not know, so that an App a Handoff left on an older version still
/// reads the newer Core.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Sidebar {
    pub rows: Vec<Node>,
    pub pinned: Vec<u32>,
    pub unseen: Vec<u32>,
    pub helpers: Helpers,
    pub focus: Option<u32>,
    pub inbox_revision: u64,
    /// Opaque, scoped to a connection. Zero for older hosts.
    pub projects_revision: u64,
    /// Each Terminal whose program is `moonship chat`, with its chat: told
    /// by the chat's own report of how it opens again. A reader of before
    /// 0.18 leaves it unread, and shows those Terminals as Terminals.
    pub chats: Vec<(u32, String)>,
    /// Each Terminal whose conversation can be followed as a chat without
    /// stopping it, with the agent's session. After `chats`, which is
    /// written, empty, before it.
    pub talks: Vec<(u32, String)>,
    /// Since which second the Agent in a Terminal works, waits, rests or is
    /// gone, by the clock of the computer it runs on: none where that is
    /// not known, and none from a Core before 0.24.
    pub since: Vec<(u32, u64)>,
    /// That clock, as this is told. Another computer's may be hours off.
    pub clock: u64,
    /// Each Terminal whose agent was started through a profile other than
    /// the agent's own, with that profile's id. After the clock, where a
    /// reader of 0.24 stops.
    pub profiles: Vec<(u32, String)>,
    /// Whether the computer is kept awake while its agents work, as its
    /// Core holds it now. After the profiles, where a reader of 0.25 stops,
    /// and told only while it holds.
    pub awake: bool,
    /// How it is told to hold, where it does not now (0.31): 0 while agents
    /// work (or not told), 1 always, 2 never. Told in the same flag: 1 is
    /// "held" to every reader, 2 is never and 3 always, which a reader of
    /// before reads as not held.
    pub awake_as: u8,
    /// Each Terminal in a workspace, with that workspace's id: told with
    /// the Terminal, so that a window shows its tab among the rest at once
    /// and not alone until the next listing (0.29). After `awake`, where a
    /// reader of 0.28 stops, which is then told also when it does not hold.
    pub workspaces: Vec<(u32, String)>,
    /// The rows a person put away, the workspaces muted and the rows they
    /// looked at lately (0.29). After the workspaces.
    pub list: crate::rows::Told,
    /// How the notifications changed, and how many are unread (0.29). After
    /// the list; the three are told, each with its count, only where one of
    /// them holds any, and then the awake flag once more, so that it still
    /// ends the answer.
    pub notices: (u64, u32),
    /// Each Terminal whose conversation waits for its plan, which its
    /// program told beside the error a reader of before shows (0.29). After
    /// the notifications, with its count, and before the flag again.
    pub plans: Vec<(u32, crate::plan_stop::PlanStop)>,
    /// Each Helper whose conversation the one chat shows, with the name it
    /// is told by. Not among `talks`: a reader that shows Helpers in a view
    /// of its own would draw both. After the plans and the flag, where that
    /// reader stops, and only where there is any; the flag then ends the
    /// answer once more.
    pub helper_chats: Vec<(u32, String)>,
    /// Each Terminal whose agent is asleep, since which second. After the
    /// Helpers and the flag, only where there is any, and the flag again.
    pub asleep: Vec<(u32, u64)>,
    /// The updates and installs of agents the computer keeps, as
    /// `updates::told` writes them: empty where there are none. After the
    /// agents asleep and the flag, only where there is any, and the flag
    /// again.
    pub updates: String,
    /// When a person last wrote in each workspace, to each agent and in each
    /// project, and when they last looked at it (0.50). After the updates and
    /// the flag, and the flag again.
    pub wrote: Vec<Wrote>,
    /// Whether the computer tells that at all: one that does tells the part
    /// also where there is nothing in it, and one of before never.
    pub tells_wrote: bool,
    /// What else the computer says of the rows of the list, a line each, as
    /// `rows::Rows::said` writes them: a line of a later version is passed by
    /// (0.51). After when a person wrote and the flag, and the flag again.
    /// None from a computer that does not tell it, which does not know what
    /// goes with it either: marking a conversation as unread, and keeping one
    /// from being marked as Done.
    pub said: Option<Vec<String>>,
}

impl Sidebar {
    pub fn with_projects(mut self, revision: u64) -> Self {
        self.projects_revision = revision;
        self
    }

    pub fn contains(&self, id: u32) -> bool {
        self.helpers.parent(id).is_some() || self.rows.iter().any(|row| row.contains(id))
    }

    /// The same once some Terminals are closed, one after another: what is
    /// left takes their room, and what comes in front of one that is looked
    /// at does. A window shows this while it can still take the close back.
    /// Which chats and conversations there are is left as it was: those of
    /// the Terminals that close go on until then. `stands` tells where the
    /// workspaces are.
    pub fn without(&self, closed: &[u32], stands: &BTreeMap<String, Stands>) -> Sidebar {
        let mut layout = Layout {
            rows: self.rows.clone(),
            pinned: self.pinned.iter().copied().collect(),
            unseen: self.unseen.iter().copied().collect(),
            helpers: self.helpers.clone(),
            focus: self.focus,
            workspaces: self.workspaces.iter().cloned().collect(),
            stands: stands.clone(),
            ..Layout::default()
        };
        for &id in closed {
            if layout.contains(id) {
                layout.remove(id);
            }
        }
        let Sidebar { rows, pinned, unseen, helpers, focus, .. } = layout.sidebar();
        Sidebar { rows, pinned, unseen, helpers, focus, ..self.clone() }
    }

    /// Tells by the clock that says `now` since when everything is as it
    /// is, and not by that of the computer this came from.
    pub fn by_clock(mut self, now: u64) -> Self {
        for (_, since) in self.since.iter_mut().chain(&mut self.asleep) {
            *since = now.saturating_sub(self.clock.saturating_sub(*since));
        }
        self.list = std::mem::take(&mut self.list).by_clock(self.clock, now);
        let clock = self.clock;
        self.plans = std::mem::take(&mut self.plans).into_iter().map(|(id, stop)| (id, stop.by_clock(clock, now))).collect();
        self.wrote.iter_mut().for_each(|one| one.by_clock(clock, now));
        self.clock = now;
        self
    }

    pub fn write(&self, w: &mut Writer) {
        self.helpers.write_rows(&self.rows, w);
        for ids in [&self.pinned, &self.unseen] {
            w.u32(ids.len() as u32);
            for &id in ids {
                w.u32(id);
            }
        }
        self.helpers.write(w);
        w.u32(self.focus.map_or(0, |id| id.wrapping_add(1)));
        // Older readers stop after what they know. That the talks are
        // counted, also none, tells a phone that conversations are followed
        // here.
        w.u64(self.inbox_revision).u64(self.projects_revision);
        for named in [&self.chats, &self.talks] {
            w.u32(named.len() as u32);
            for (id, name) in named {
                w.u32(*id).str(name);
            }
        }
        w.u32(self.since.len() as u32);
        for &(id, since) in &self.since {
            w.u32(id).u64(since);
        }
        w.u64(self.clock);
        // Only where there is one, so that all else is told byte for byte
        // as 0.24 told it.
        let updates = !self.updates.is_empty() || self.tells_wrote;
        let asleep = !self.asleep.is_empty() || updates;
        let tail = !self.workspaces.is_empty() || !self.list.is_empty() || self.notices != (0, 0) || !self.plans.is_empty() || !self.helper_chats.is_empty() || asleep;
        let flag = self.awake_flag();
        if !self.profiles.is_empty() || flag != 0 || tail {
            w.u32(self.profiles.len() as u32);
            for (id, profile) in &self.profiles {
                w.u32(*id).str(profile);
            }
        }
        if flag != 0 || tail {
            w.u32(flag);
        }
        // What 0.29 tells comes after the awake flag, where a reader of
        // 0.28 stops, and only where there is any: each Terminal in a
        // workspace with that workspace's id; then the rows a person put
        // away, the workspaces muted and the rows looked at lately; then how
        // the notifications changed and how many are unread; then each
        // Terminal whose conversation waits for its plan. Each list is told
        // with its count first, also where it holds none.
        if tail {
            w.u32(self.workspaces.len() as u32);
            for (id, workspace) in &self.workspaces {
                w.u32(*id).str(workspace);
            }
            self.list.write(w);
            w.u64(self.notices.0).u32(self.notices.1);
            w.u32(self.plans.len() as u32);
            for (id, stop) in &self.plans {
                w.u32(*id);
                stop.write(w);
            }
            // The awake flag ends the answer, as it has since 0.26: told
            // again after them, and this last one is the one read.
            w.u32(flag);
            // The Helpers the chat shows, where there is any, and the flag
            // again: one reader takes the one after the plans, another the
            // answer's last four bytes.
            if !self.helper_chats.is_empty() || asleep {
                w.u32(self.helper_chats.len() as u32);
                for (id, session) in &self.helper_chats {
                    w.u32(*id).str(session);
                }
                w.u32(flag);
            }
            // The agents asleep in the same way.
            if asleep {
                w.u32(self.asleep.len() as u32);
                for &(id, since) in &self.asleep {
                    w.u32(id).u64(since);
                }
                w.u32(flag);
            }
            // And the updates of agents.
            if updates {
                w.str(&self.updates).u32(flag);
            }
            // And when a person last wrote in what the list shows.
            if self.tells_wrote {
                w.u32(self.wrote.len() as u32);
                for one in &self.wrote {
                    one.write(w);
                }
                w.u32(flag);
                // And what else there is to say of the rows.
                if let Some(said) = &self.said {
                    w.strs(said).u32(flag);
                }
            }
        }
    }

    /// The flag that tells whether it holds, and how it is told to (0.31).
    fn awake_flag(&self) -> u32 {
        match (self.awake, self.awake_as) {
            (true, _) => 1,
            (false, 2) => 2,
            (false, 1) => 3,
            _ => 0,
        }
    }

    /// Reads the fields this version knows, and leaves the rest unread.
    pub fn read(r: &mut Reader) -> Option<Sidebar> {
        let mut budget = r.0.len();
        let n = r.u32()?;
        let mut rows = (0..n).map(|_| Node::decode(r, 0, &mut budget)).collect::<Option<_>>()?;
        let mut ids = || -> Option<Vec<u32>> {
            let n = r.u32()? as usize;
            if n > r.0.len() / 4 {
                return None;
            }
            (0..n).map(|_| r.u32()).collect()
        };
        let (pinned, unseen) = (ids()?, ids()?);
        let helpers = Helpers::read(r, &mut rows, &mut true)?;
        let focus = r.u32()?.checked_sub(1);
        let inbox_revision = if r.0.is_empty() { 0 } else { r.u64()? };
        let projects_revision = if r.0.len() >= 8 { r.u64()? } else { 0 };
        let mut named = || match r.u32() {
            Some(n) if n as usize <= r.0.len() / 8 => (0..n).map(|_| Some((r.u32()?, r.str()?))).collect::<Option<Vec<_>>>(),
            Some(_) => None,
            None => Some(Vec::new()),
        };
        let (chats, talks) = (named()?, named()?);
        let since = match r.u32() {
            Some(n) if n as usize <= r.0.len() / 12 => (0..n).map(|_| Some((r.u32()?, r.u64()?))).collect::<Option<_>>()?,
            Some(_) => return None,
            None => Vec::new(),
        };
        let clock = r.u64().unwrap_or_default();
        let profiles = match r.u32() {
            Some(n) if n as usize <= r.0.len() / 8 => (0..n).map(|_| Some((r.u32()?, r.str()?))).collect::<Option<Vec<_>>>()?,
            Some(_) => return None,
            None => Vec::new(),
        };
        let mut flag = r.u32().unwrap_or(0);
        // What 0.29 tells after that, read forward in the order it is told.
        let workspaces = match r.u32() {
            Some(n) if n as usize <= r.0.len() / 8 => (0..n).map(|_| Some((r.u32()?, r.str()?))).collect::<Option<Vec<_>>>()?,
            Some(_) => return None,
            None => Vec::new(),
        };
        // What the list is told: a part that does not read leaves the rows
        // as they stand.
        let list = crate::rows::Told::read(r).unwrap_or_default();
        let notices = r.u64().zip(r.u32()).unwrap_or_default();
        // Each takes 24 bytes at least: its number, its case's, the time
        // and its name's length. One whose case is of a later version is
        // passed by; one that does not read leaves the flag unread.
        let mut plans = Vec::new();
        if let Some(n) = r.u32()
            && n as usize <= r.0.len() / 24
        {
            for _ in 0..n {
                let Some((id, stop)) = r.u32().zip(crate::plan_stop::PlanStop::read(r)) else { break };
                plans.extend(stop.map(|stop| (id, stop)));
            }
        }
        // The flag told again at the end, where it closes every answer.
        if let Some(last) = r.u32() {
            flag = last;
        }
        // What does not read leaves the Helpers to their own consoles.
        let helper_chats = match r.u32() {
            Some(n) if n as usize <= r.0.len() / 8 => (0..n).map(|_| Some((r.u32()?, r.str()?))).collect::<Option<Vec<_>>>(),
            _ => None,
        };
        // Behind them and the flag, the agents asleep.
        let asleep = match helper_chats.is_some().then(|| r.u32().and(r.u32())).flatten() {
            Some(n) if n as usize <= r.0.len() / 12 => (0..n).map(|_| Some((r.u32()?, r.u64()?))).collect::<Option<Vec<_>>>(),
            _ => None,
        };
        // Behind those and the flag, the updates of agents.
        let updates = asleep.is_some().then(|| r.u32().and_then(|_| r.str())).flatten();
        // Behind them and the flag, when a person wrote and looked: a part
        // that does not read whole is not told.
        let wrote = match updates.is_some().then(|| r.u32().and(r.u32())).flatten() {
            Some(n) if n as usize <= r.0.len() / Wrote::LEAST => (0..n).map(|_| Wrote::read(r)).collect::<Option<Vec<_>>>(),
            _ => None,
        };
        let said = wrote.is_some().then(|| r.u32().and_then(|_| r.strs())).flatten();
        let (helper_chats, asleep, updates) = (helper_chats.unwrap_or_default(), asleep.unwrap_or_default(), updates.unwrap_or_default());
        let (tells_wrote, wrote) = (wrote.is_some(), wrote.into_iter().flatten().flatten().collect());
        let (awake, awake_as) = (flag == 1, match flag {
            2 => 2,
            3 => 1,
            _ => 0,
        });
        Some(Sidebar { rows, pinned, unseen, helpers, focus, inbox_revision, projects_revision, chats, talks, since, clock, profiles, awake, awake_as, workspaces, list, notices, plans, helper_chats, asleep, updates, wrote, tells_wrote, said })
    }
}

/// As `moonship layout` prints it: a line for each row, in the order the
/// Sidebar shows them, `tab <id>` or `split <parts>`; then the Pins, the
/// Terminals the user has not looked at, each Helper with its opener, and the
/// Terminal the Main area shows.
impl fmt::Display for Sidebar {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for row in &self.rows {
            match row {
                Node::Terminal(id) => writeln!(f, "tab {id}")?,
                split => writeln!(f, "split {split}")?,
            }
        }
        let list = |ids: &[u32]| ids.iter().map(u32::to_string).collect::<Vec<_>>().join(" ");
        if !self.pinned.is_empty() {
            writeln!(f, "pinned {}", list(&self.pinned))?;
        }
        if !self.unseen.is_empty() {
            writeln!(f, "unseen {}", list(&self.unseen))?;
        }
        for (helper, agent) in &self.helpers.parents {
            writeln!(f, "helper {helper} {agent}")?;
        }
        if let Some(id) = self.focus {
            writeln!(f, "focus {id}")?;
        }
        for (id, chat) in &self.chats {
            writeln!(f, "chat {id} {chat}")?;
        }
        if !self.talks.is_empty() {
            writeln!(f, "talks {}", list(&self.talks.iter().map(|(id, _)| *id).collect::<Vec<_>>()))?;
        }
        for (id, profile) in &self.profiles {
            writeln!(f, "profile {id} {profile}")?;
        }
        // Its plan's stop: the way it waits, the time (0 for none) and the
        // limit's name.
        for (id, stop) in &self.plans {
            writeln!(f, "plan {id} {} {} {}", stop.case.word(), stop.until.unwrap_or(0), stop.limit)?;
        }
        if !self.helper_chats.is_empty() {
            writeln!(f, "helper-chats {}", list(&self.helper_chats.iter().map(|(id, _)| *id).collect::<Vec<_>>()))?;
        }
        if !self.asleep.is_empty() {
            writeln!(f, "asleep {}", list(&self.asleep.iter().map(|(id, _)| *id).collect::<Vec<_>>()))?;
        }
        Ok(())
    }
}

/// Finds the divider on `side` of the part of `node` that holds `id`: the
/// path from `node` to the row or column it divides, and the part before
/// it. The innermost such divider is found; whether `node` holds `id` is
/// returned.
fn divider(node: &Node, id: u32, side: Side, path: &mut Vec<usize>, found: &mut Option<(Vec<usize>, usize)>) -> bool {
    let (across, parts) = match node {
        Node::Terminal(t) => return *t == id,
        Node::Row(parts) => (matches!(side, Side::Left | Side::Right), parts),
        Node::Column(parts) => (matches!(side, Side::Up | Side::Down), parts),
    };
    for (i, (part, _)) in parts.iter().enumerate() {
        path.push(i);
        let holds = divider(part, id, side, path, found);
        path.pop();
        if holds {
            let before = match side {
                Side::Right | Side::Down => (i + 1 < parts.len()).then_some(i),
                Side::Left | Side::Up => i.checked_sub(1),
            };
            if found.is_none()
                && across
                && let Some(before) = before
            {
                *found = Some((path.clone(), before));
            }
            return true;
        }
    }
    false
}

/// Puts the divider after part `before` of a row or column `at` millionths
/// of the way across it, its weights made millionths first: a divider is
/// put where a pointer put it, which a whole millionth always reaches.
fn divide_at(parts: &mut [(Node, u64)], before: usize, at: u32) {
    const WHOLE: u128 = 1_000_000;
    let total: u128 = parts.iter().map(|(_, w)| u128::from(*w)).sum();
    let (mut sum, mut edge) = (0, 0);
    for (_, w) in parts.iter_mut() {
        sum += u128::from(*w);
        let next = (sum * WHOLE / total) as u64;
        *w = (next - edge).max(1);
        edge = next;
    }
    let start: u64 = parts[..before].iter().map(|(_, w)| w).sum();
    let both = parts[before].1 + parts[before + 1].1;
    let first = crate::between(u64::from(at).saturating_sub(start), 1, both - 1);
    parts[before].1 = first;
    parts[before + 1].1 = both - first;
}

/// How a request names a side on the wire.
pub fn side_code(side: Side) -> u32 {
    side.code()
}

pub fn side_from_code(code: u32) -> Option<Side> {
    Side::from_code(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a window shows of a close it can still take back is what its
    /// Core tells once those Terminals did close: also a Split left with one
    /// Pane, a Helper whose opener goes, a tab pinned, and what comes in
    /// front.
    #[test]
    fn a_sidebar_without_what_closes_is_as_its_core_tells_it_afterwards() {
        let mut layout = Layout::default();
        for id in 1..=6 {
            layout.add(id);
        }
        layout.join(3, 2, Side::Right).unwrap();
        layout.add_helper(7, 4);
        layout.add_helper(8, 7);
        layout.pin(1, true).unwrap();
        for (front, closed) in [(3, vec![3]), (2, vec![2, 3]), (4, vec![8, 7, 4]), (4, vec![4]), (8, vec![4]), (6, vec![6]), (1, vec![1, 5]), (5, vec![1, 2, 3, 8, 7, 4, 5, 6]), (6, vec![2]), (6, vec![99])] {
            layout.focus(front).unwrap();
            let before = layout.sidebar();
            let mut after = Layout { rows: layout.rows.clone(), pinned: layout.pinned.clone(), helpers: layout.helpers.clone(), focus: layout.focus, ..Layout::default() };
            closed.iter().filter(|id| before.contains(**id)).for_each(|&id| after.remove(id));
            assert_eq!(before.without(&closed, &BTreeMap::new()), after.sidebar(), "{front} in front, {closed:?} closed");
        }
        // What there was before is told again once nothing closes any more.
        assert_eq!(layout.sidebar().without(&[], &BTreeMap::new()), layout.sidebar());
    }

    #[test]
    fn the_chats_a_sidebar_names_read_back_and_a_reader_of_before_reads_the_rest() {
        let sidebar = Sidebar { rows: vec![Node::Terminal(3), Node::Terminal(4)], focus: Some(4), chats: vec![(4, "0123456789abcdef0123456789abcdef".into())], ..Sidebar::default() };
        let mut w = Writer::default();
        sidebar.write(w.tag(13));
        let bytes = w.finish();
        assert_eq!(Sidebar::read(&mut Reader(&bytes[5..])), Some(sidebar.clone()));
        // Before 0.18 a reader stopped at the revisions: it finds them zero.
        let end = bytes.len() - (4 + 4 + 4 + 32) - 4 - (4 + 8);
        let older = Sidebar::read(&mut Reader(&bytes[5..end])).unwrap();
        assert_eq!(older, Sidebar { chats: Vec::new(), ..sidebar });
        assert!(format!("{older}").lines().all(|line| !line.starts_with("chat ")));
    }

    /// How a reader of 0.18 reads a Sidebar: up to its chats, the rest left
    /// unread.
    fn read_as_0_18(bytes: &[u8]) -> Option<Sidebar> {
        let mut r = Reader(bytes);
        let mut budget = r.0.len();
        let n = r.u32()?;
        let mut rows = (0..n).map(|_| Node::decode(&mut r, 0, &mut budget)).collect::<Option<_>>()?;
        let mut ids = || -> Option<Vec<u32>> { (0..r.u32()?).map(|_| r.u32()).collect() };
        let (pinned, unseen) = (ids()?, ids()?);
        let helpers = Helpers::read(&mut r, &mut rows, &mut true)?;
        let focus = r.u32()?.checked_sub(1);
        let inbox_revision = if r.0.is_empty() { 0 } else { r.u64()? };
        let projects_revision = if r.0.len() >= 8 { r.u64()? } else { 0 };
        let chats = match r.u32() {
            Some(n) if n as usize <= r.0.len() / 8 => (0..n).map(|_| Some((r.u32()?, r.str()?))).collect::<Option<_>>()?,
            Some(_) => return None,
            None => Vec::new(),
        };
        Some(Sidebar { rows, pinned, unseen, helpers, focus, inbox_revision, projects_revision, chats, ..Sidebar::default() })
    }

    #[test]
    fn the_talks_a_sidebar_names_come_last_and_readers_of_before_read_the_rest() {
        let chat = "0123456789abcdef0123456789abcdef".to_owned();
        for chats in [vec![], vec![(4, chat)]] {
            let talks = vec![(3, "0c1d2e3f-0000-4000-8000-000000000003".to_owned()), (5, "0c1d2e3f-0000-4000-8000-000000000005".to_owned())];
            let sidebar = Sidebar { rows: vec![Node::Terminal(3), Node::Terminal(4), Node::Terminal(5)], focus: Some(4), chats: chats.clone(), talks, ..Sidebar::default() };
            let mut w = Writer::default();
            sidebar.write(w.tag(13));
            let bytes = w.finish();
            assert_eq!(crate::wire::Reply::decode(&bytes[4..]), Some(crate::wire::Reply::Sidebar(Box::new(sidebar.clone()))));
            // A reader of 0.18 reads the chats, a count of none among them.
            assert_eq!(read_as_0_18(&bytes[5..]), Some(Sidebar { talks: Vec::new(), ..sidebar.clone() }));
            // Before 0.18 a reader stopped at the revisions.
            let end = bytes.len() - chats.iter().chain(&sidebar.talks).map(|(_, name)| 4 + 4 + name.len()).sum::<usize>() - 2 * 4 - (4 + 8);
            let older = Sidebar::read(&mut Reader(&bytes[5..end])).unwrap();
            assert_eq!(older, Sidebar { chats: Vec::new(), talks: Vec::new(), ..sidebar });
        }
        // With none, their counts are there: so a phone knows that
        // conversations are followed here.
        let sidebar = Sidebar { rows: vec![Node::Terminal(4)], ..Sidebar::default() };
        let mut w = Writer::default();
        sidebar.write(w.tag(13));
        let bytes = w.finish();
        assert!(bytes.ends_with(&[0; 8 + 8 + 4 + 4 + (4 + 8)]));
        assert_eq!(Sidebar::read(&mut Reader(&bytes[5..])).as_ref(), Some(&sidebar));
        assert_eq!(read_as_0_18(&bytes[5..]), Some(sidebar));
    }

    #[test]
    fn which_profile_an_agent_runs_in_is_told_after_what_a_reader_of_before_reads() {
        let plain = Sidebar { rows: vec![Node::Terminal(3), Node::Terminal(4)], since: vec![(3, 5000)], clock: 5060, ..Sidebar::default() };
        let told = Sidebar { profiles: vec![(4, "claude@work".to_owned())], ..plain.clone() };
        let bytes = |sidebar: &Sidebar| {
            let mut w = Writer::default();
            sidebar.write(w.tag(13));
            w.finish()
        };
        let (before, after) = (bytes(&plain), bytes(&told));
        // With none, byte for byte as 0.24 told it: the clock is the end.
        assert!(before.ends_with(&5060u64.to_le_bytes()));
        // With one, it follows the clock, and a reader that stops there has all the rest.
        let more = 4 + 4 + 4 + "claude@work".len();
        assert_eq!(after.len(), before.len() + more);
        assert_eq!(after[5..after.len() - more], before[5..]);
        assert_eq!(Sidebar::read(&mut Reader(&after[5..])).as_ref(), Some(&told));
        assert_eq!(Sidebar::read(&mut Reader(&after[5..after.len() - more])).as_ref(), Some(&plain));
        // A count that cannot be is no Sidebar.
        let mut torn = after.clone();
        let at = torn.len() - more;
        torn[at..at + 4].copy_from_slice(&9u32.to_le_bytes());
        assert_eq!(Sidebar::read(&mut Reader(&torn[5..])), None);
    }

    #[test]
    fn that_the_computer_is_kept_awake_is_told_last_and_only_while_it_is() {
        let bytes = |sidebar: &Sidebar| {
            let mut w = Writer::default();
            sidebar.write(w.tag(13));
            w.finish()
        };
        let plain = Sidebar { rows: vec![Node::Terminal(3)], since: vec![(3, 5000)], clock: 5060, ..Sidebar::default() };
        let named = Sidebar { profiles: vec![(3, "claude@work".to_owned())], ..plain.clone() };
        for sidebar in [plain, named] {
            let held = Sidebar { awake: true, ..sidebar.clone() };
            let (before, after) = (bytes(&sidebar), bytes(&held));
            // After the profiles, counted also where there are none: what a
            // reader of 0.25 stops at is all as it was.
            let more = if sidebar.profiles.is_empty() { 4 + 4 } else { 4 };
            assert_eq!((after.len(), &after[5..after.len() - more], &after[after.len() - 4..]), (before.len() + more, &before[5..], &1u32.to_le_bytes()[..]));
            assert_eq!(Sidebar::read(&mut Reader(&after[5..])).as_ref(), Some(&held));
            // What a Core of before tells, or one that holds nothing: not held.
            assert_eq!(Sidebar::read(&mut Reader(&before[5..])).as_ref(), Some(&sidebar));
            assert_eq!(Sidebar::read(&mut Reader(&after[5..after.len() - 4])), Some(sidebar.clone()));
            // How it is told to hold, where it does not (0.31), in the same
            // flag: a reader of before reads both as not held.
            for awake_as in [1, 2] {
                let told = Sidebar { awake_as, ..sidebar.clone() };
                let said = bytes(&told);
                assert_eq!(&said[said.len() - 4..], &(if awake_as == 2 { 2u32 } else { 3 }).to_le_bytes()[..]);
                assert_eq!(Sidebar::read(&mut Reader(&said[5..])).as_ref(), Some(&told));
                assert_ne!(u32::from_le_bytes(said[said.len() - 4..].try_into().unwrap()), 1);
            }
            // Held, it says held to every reader, however it is told to.
            let both = Sidebar { awake: true, awake_as: 1, ..sidebar.clone() };
            assert_eq!(&bytes(&both)[bytes(&both).len() - 4..], &1u32.to_le_bytes()[..]);
        }
    }

    #[test]
    fn a_terminals_workspace_is_told_after_what_a_reader_of_0_28_reads() {
        let bytes = |sidebar: &Sidebar| {
            let mut w = Writer::default();
            sidebar.write(w.tag(13));
            w.finish()
        };
        let plain = Sidebar { rows: vec![Node::Terminal(3)], since: vec![(3, 5000)], clock: 5060, ..Sidebar::default() };
        let placed = Sidebar { workspaces: vec![(3, "w1".to_owned())], ..plain.clone() };
        let after = bytes(&placed);
        assert_eq!(Sidebar::read(&mut Reader(&after[5..])).as_ref(), Some(&placed));
        // All before is as without it; then no profiles and not awake, as a
        // reader of 0.28 reads them, though the awake mark is told now where
        // it does not hold; then the workspaces, which it leaves unread, an
        // empty list, the notifications unchanged, no plan's stop and the
        // flag again.
        let more = 4 + 4 + 4 + 4 + 4 + "w1".len() + 3 * 4 + 8 + 4 + 4 + 4;
        assert_eq!(after[5..after.len() - more], bytes(&plain)[5..]);
        assert_eq!(after[after.len() - more..after.len() - more + 8], [0u8; 8]);
        assert_eq!(Sidebar::read(&mut Reader(&after[5..after.len() - more + 8])), Some(plain));
    }

    #[test]
    fn what_the_person_put_away_comes_after_the_awake_and_a_reader_of_0_28_reads_all_before_it_as_it_was() {
        use crate::rows::{Mark, Put, Row, Told, Why};
        let plain = Sidebar { rows: vec![Node::Terminal(3)], since: vec![(3, 5000)], clock: 5060, ..Sidebar::default() };
        let list = Told { marks: vec![(Row::Terminal(3), Mark { put: Put::Snoozed(9000), at: 5000, why: Why::Person })], muted: vec!["ab".repeat(16)], touched: vec![] };
        let told = Sidebar { list, notices: (4, 2), ..plain.clone() };
        let mut w = Writer::default();
        told.write(w.tag(13));
        let bytes = w.finish();
        assert_eq!(Sidebar::read(&mut Reader(&bytes[5..])).as_ref(), Some(&told));
        // Where nothing is put away it is all told as 0.28 told it; with
        // something, that comes first byte for byte, then no profile and
        // not awake, where a reader of 0.28 stops.
        let mut w = Writer::default();
        plain.write(w.tag(13));
        let before = w.finish();
        assert!(before.ends_with(&5060u64.to_le_bytes()));
        assert_eq!((&bytes[5..before.len()], &bytes[before.len()..before.len() + 8]), (&before[5..], &[0u8; 8][..]));
        // What is cut anywhere after the clock never fails the rows.
        for end in before.len()..bytes.len() {
            let read = Sidebar::read(&mut Reader(&bytes[5..end])).expect("the rows read");
            assert_eq!((read.rows, read.since), (plain.rows.clone(), plain.since.clone()));
        }
        // The awake flag still ends the answer, told again after the list.
        let held = Sidebar { awake: true, ..told };
        let mut w = Writer::default();
        held.write(w.tag(13));
        let bytes = w.finish();
        assert!(bytes.ends_with(&1u32.to_le_bytes()));
        assert_eq!(Sidebar::read(&mut Reader(&bytes[5..])), Some(held));
    }

    #[test]
    fn what_0_29_tells_after_the_awake_flag_is_read_forward_and_a_reader_of_before_reads_what_it_knew() {
        use crate::rows::{Mark, Put, Row, Told, Why};
        let bytes = |sidebar: &Sidebar| {
            let mut w = Writer::default();
            sidebar.write(w.tag(13));
            w.finish()
        };
        let plain = Sidebar { rows: vec![Node::Terminal(3), Node::Terminal(4)], since: vec![(3, 5000)], clock: 5060, profiles: vec![(4, "claude@work".to_owned())], ..Sidebar::default() };
        let workspaces = vec![(3, "w1".to_owned()), (4, "w22".to_owned())];
        let list = Told { marks: vec![(Row::Workspace("w1".to_owned()), Mark { put: Put::Done, at: 5000, why: Why::Merged })], muted: vec!["w22".to_owned()], touched: vec![(Row::Terminal(4), 5050)] };
        let stop = crate::plan_stop::PlanStop { case: crate::plan_stop::Case::GoesOn, until: Some(9000), limit: "5-hour limit".to_owned() };
        let plans = vec![(3, stop.clone()), (4, crate::plan_stop::PlanStop { case: crate::plan_stop::Case::WillNot(crate::plan_stop::Missed::Terminal), until: None, ..stop })];
        let cases = [
            plain.clone(),
            Sidebar { workspaces: workspaces.clone(), ..plain.clone() },
            Sidebar { list: list.clone(), notices: (7, 1), ..plain.clone() },
            Sidebar { plans: plans.clone(), ..plain.clone() },
            Sidebar { workspaces, list, notices: (7, 1), plans, ..plain.clone() },
        ];
        for case in cases.into_iter().flat_map(|case| [Sidebar { awake: true, ..case.clone() }, case]) {
            let told = bytes(&case);
            // Read whole, forward.
            assert_eq!(Sidebar::read(&mut Reader(&told[5..])).as_ref(), Some(&case));
            // As 0.28 told it, byte for byte up to its awake flag, where a
            // reader of 0.28 stops and finds all it knew.
            let of_0_28 = Sidebar { workspaces: Vec::new(), list: Told::default(), notices: (0, 0), plans: Vec::new(), ..case.clone() };
            // The flag is told, as not held, also where only what comes
            // after it is.
            let before = bytes(&of_0_28);
            let flagged = case.awake || case != of_0_28;
            let flag_end = if flagged && !case.awake { before.len() + 4 } else { before.len() };
            assert_eq!(told[5..before.len()], before[5..]);
            assert_eq!(Sidebar::read(&mut Reader(&told[5..flag_end])), Some(of_0_28.clone()));
            // Where the flag is told, a reader of 0.25 stops after the
            // profiles, before it; and it is the last four bytes, where the
            // answer has ended so since 0.26.
            if flagged {
                assert_eq!(told[flag_end - 4..flag_end], u32::from(case.awake).to_le_bytes());
                let of_0_25 = Sidebar { awake: false, ..of_0_28 };
                assert_eq!(Sidebar::read(&mut Reader(&told[5..flag_end - 4])), Some(of_0_25));
                assert_eq!(told[told.len() - 4..], u32::from(case.awake).to_le_bytes());
            }
        }
    }

    #[test]
    fn the_helpers_the_chat_shows_come_after_the_flag_of_before_and_the_flag_ends_the_answer_again() {
        let bytes = |sidebar: &Sidebar| {
            let mut w = Writer::default();
            sidebar.write(w.tag(13));
            w.finish()
        };
        let stop = crate::plan_stop::PlanStop { case: crate::plan_stop::Case::GoesOn, until: Some(9000), limit: "5-hour limit".to_owned() };
        let placed = Sidebar { rows: vec![Node::Terminal(3), Node::Terminal(4)], since: vec![(3, 5000)], clock: 5060, workspaces: vec![(3, "w1".to_owned())], plans: vec![(3, stop)], ..Sidebar::default() };
        let helper_chats = vec![(4, "ab".repeat(16)), (9, "cd".repeat(16))];
        for (awake, awake_as, flag) in [(true, 0, 1u32), (false, 0, 0), (false, 2, 2)] {
            let before = Sidebar { awake, awake_as, ..placed.clone() };
            let told = Sidebar { helper_chats: helper_chats.clone(), ..before.clone() };
            let (without, with) = (bytes(&before), bytes(&told));
            assert_eq!(Sidebar::read(&mut Reader(&with[5..])).as_ref(), Some(&told));
            // A reader that stops at the flag after the plans finds all it
            // knew, byte for byte, and one that takes the answer's end for
            // the flag finds it there.
            assert_eq!(with[5..without.len()], without[5..]);
            assert_eq!(with[with.len() - 4..], flag.to_le_bytes());
            assert_eq!(Sidebar::read(&mut Reader(&with[5..without.len()])).as_ref(), Some(&before));
            // Cut short, they are left to their consoles and the rest reads.
            for end in without.len()..with.len() - 4 {
                assert_eq!(Sidebar::read(&mut Reader(&with[5..end])).as_ref(), Some(&before));
            }
        }
        // Alone, after a Sidebar that told none of what comes before them.
        let alone = Sidebar { rows: vec![Node::Terminal(4)], helper_chats: vec![(4, "ab".repeat(16))], clock: 5060, ..Sidebar::default() };
        assert_eq!(Sidebar::read(&mut Reader(&bytes(&alone)[5..])).as_ref(), Some(&alone));
        assert!(alone.to_string().ends_with("helper-chats 4\n"), "{alone}");
        // They are none of the conversations another reader follows.
        assert!(alone.talks.is_empty());
    }

    #[test]
    fn the_agents_asleep_come_after_what_a_reader_of_before_reads_and_go_by_the_same_clock() {
        let bytes = |sidebar: &Sidebar| {
            let mut w = Writer::default();
            sidebar.write(w.tag(13));
            w.finish()
        };
        let plain = Sidebar { rows: vec![Node::Terminal(3), Node::Terminal(4)], since: vec![(3, 5000)], clock: 5060, ..Sidebar::default() };
        let placed = Sidebar { workspaces: vec![(3, "w1".to_owned())], helper_chats: vec![(4, "ab".repeat(16))], ..plain.clone() };
        for before in [plain, placed] {
            for (awake, flag) in [(true, 1u32), (false, 0)] {
                let before = Sidebar { awake, ..before.clone() };
                let told = Sidebar { asleep: vec![(3, 5010), (4, 5020)], ..before.clone() };
                let with = bytes(&told);
                assert_eq!(Sidebar::read(&mut Reader(&with[5..])).as_ref(), Some(&told));
                assert_eq!(with[with.len() - 4..], flag.to_le_bytes());
                // Cut short, as a reader of before stops, all else reads.
                let theirs = with.len() - (4 + 2 * (4 + 8) + 4);
                for end in theirs..with.len() - 4 {
                    assert_eq!(Sidebar::read(&mut Reader(&with[5..end])).as_ref(), Some(&before), "{end}");
                }
                // A computer whose clock is an hour ahead.
                let ahead = Sidebar { clock: 5060 + 3600, asleep: vec![(3, 5010 + 3600)], ..told };
                assert_eq!(ahead.by_clock(5060).asleep, [(3, 5010)]);
            }
        }
        let alone = Sidebar { rows: vec![Node::Terminal(4)], asleep: vec![(4, 9)], ..Sidebar::default() };
        assert!(alone.to_string().ends_with("asleep 4\n"), "{alone}");
    }

    #[test]
    fn the_updates_of_agents_come_last_and_a_reader_of_before_stops_ahead_of_them() {
        let bytes = |sidebar: &Sidebar| {
            let mut w = Writer::default();
            sidebar.write(w.tag(13));
            w.finish()
        };
        let plain = Sidebar { rows: vec![Node::Terminal(3)], clock: 5060, awake: true, ..Sidebar::default() };
        for before in [plain.clone(), Sidebar { asleep: vec![(3, 5010)], helper_chats: vec![(3, "ab".repeat(16))], ..plain }] {
            let told = Sidebar { updates: r#"[{"id":1,"profile":"codex","state":"runs"}]"#.into(), ..before.clone() };
            let with = bytes(&told);
            assert_eq!(Sidebar::read(&mut Reader(&with[5..])).as_ref(), Some(&told));
            assert_eq!(with[with.len() - 4..], 1u32.to_le_bytes());
            // What a computer without any tells is what it told before.
            assert_eq!(bytes(&Sidebar { updates: String::new(), ..told.clone() }), bytes(&before));
            let theirs = with.len() - (4 + told.updates.len() + 4);
            for end in theirs..with.len() - 4 {
                assert_eq!(Sidebar::read(&mut Reader(&with[5..end])).as_ref(), Some(&before), "{end}");
            }
        }
    }

    /// When a person wrote comes behind all that a reader of before knows,
    /// where the flag ended the answer, and the flag ends it again. That the
    /// part is there says that the computer tells it, also where it knows of
    /// nothing yet.
    #[test]
    fn when_a_person_wrote_comes_last_and_a_reader_of_before_reads_what_it_knew() {
        use crate::rows::Place;
        let bytes = |sidebar: &Sidebar| {
            let mut w = Writer::default();
            sidebar.write(w.tag(13));
            w.finish()
        };
        let plain = Sidebar { rows: vec![Node::Terminal(3), Node::Terminal(4)], since: vec![(3, 5000)], clock: 5060, ..Sidebar::default() };
        let whole = Sidebar {
            workspaces: vec![(3, "ab".repeat(16))],
            helper_chats: vec![(4, "cd".repeat(16))],
            asleep: vec![(3, 5010)],
            updates: r#"[{"id":1,"profile":"codex","state":"runs"}]"#.into(),
            ..plain.clone()
        };
        let of = |kind, key: &str, wrote, looked| Wrote { kind, key: key.to_owned(), wrote, looked };
        let wrote = vec![of(Place::Workspace, &"ab".repeat(16), 4000, 5050), of(Place::Terminal, "4", 0, 5055), of(Place::Project, "/work/orbit", 4000, 5050), of(Place::Project, "", 3700, 0)];
        for (before, awake, flag) in [plain.clone(), whole].into_iter().flat_map(|before| [(before.clone(), true, 1u32), (before, false, 0)]) {
            let before = Sidebar { awake, ..before };
            assert!(!Sidebar::read(&mut Reader(&bytes(&before)[5..])).unwrap().tells_wrote);
            for wrote in [vec![], wrote.clone()] {
                let told = Sidebar { wrote, tells_wrote: true, ..before.clone() };
                let with = bytes(&told);
                assert_eq!(Sidebar::read(&mut Reader(&with[5..])).as_ref(), Some(&told));
                assert_eq!(with[with.len() - 4..], flag.to_le_bytes());
                // A reader of before stops ahead of it and has all the rest;
                // so has one of now where it is cut short.
                let theirs = with.len() - (4 + told.wrote.iter().map(|one| Wrote::LEAST + one.key.len()).sum::<usize>() + 4);
                assert_eq!(with[theirs - 4..theirs], flag.to_le_bytes());
                for end in theirs..with.len() - 4 {
                    assert_eq!(Sidebar::read(&mut Reader(&with[5..end])).as_ref(), Some(&before), "{end}");
                }
            }
        }
        // One of a kind that a later version tells is read past.
        let told = Sidebar { wrote: wrote.clone(), tells_wrote: true, ..plain };
        let mut later = bytes(&told);
        let first = later.len() - (4 + wrote.iter().map(|one| Wrote::LEAST + one.key.len()).sum::<usize>());
        later[first..first + 4].copy_from_slice(&9u32.to_le_bytes());
        assert_eq!(Sidebar::read(&mut Reader(&later[5..])), Some(Sidebar { wrote: wrote[1..].to_vec(), ..told.clone() }));
        // A computer whose clock is an hour ahead; what it does not know
        // stays so.
        let here: Vec<(u64, u64)> = Sidebar { clock: 5060 + 3600, ..told }.by_clock(5060).wrote.iter().map(|one| (one.wrote, one.looked)).collect();
        assert_eq!(here, [(400, 1450), (0, 1455), (400, 1450), (100, 0)]);
    }

    #[test]
    fn what_else_is_said_of_the_rows_comes_last_and_a_reader_of_before_reads_what_it_knew() {
        let bytes = |sidebar: &Sidebar| {
            let mut w = Writer::default();
            sidebar.write(w.tag(13));
            w.finish()
        };
        let wrote = vec![Wrote { kind: crate::rows::Place::Terminal, key: "3".into(), wrote: 4000, looked: 5050 }];
        for (awake, wrote) in [(true, wrote), (false, vec![])] {
            let before = Sidebar { rows: vec![Node::Terminal(3)], clock: 5060, awake, wrote, tells_wrote: true, ..Sidebar::default() };
            for said in [vec![], vec!["kept 3".to_owned(), "a line of a later version".to_owned()]] {
                let told = Sidebar { said: Some(said.clone()), ..before.clone() };
                let with = bytes(&told);
                assert_eq!(Sidebar::read(&mut Reader(&with[5..])).as_ref(), Some(&told));
                let flag = u32::from(awake).to_le_bytes();
                assert_eq!(with[with.len() - 4..], flag);
                let theirs = with.len() - (4 + said.iter().map(|line| 4 + line.len()).sum::<usize>() + 4);
                assert_eq!(with[theirs - 4..theirs], flag);
                for end in theirs..with.len() - 4 {
                    assert_eq!(Sidebar::read(&mut Reader(&with[5..end])).as_ref(), Some(&before), "{end}");
                }
            }
        }
    }

    #[test]
    fn since_when_each_agent_is_as_it_is_comes_last_with_the_clock_it_is_told_by() {
        let talks = vec![(3, "0c1d2e3f-0000-4000-8000-000000000003".to_owned())];
        let sidebar = Sidebar { rows: vec![Node::Terminal(3), Node::Terminal(4)], talks, since: vec![(3, 5000), (4, 4400)], clock: 5060, ..Sidebar::default() };
        let mut w = Writer::default();
        sidebar.write(w.tag(13));
        let bytes = w.finish();
        assert_eq!(Sidebar::read(&mut Reader(&bytes[5..])), Some(sidebar.clone()));
        assert!(bytes.ends_with(&5060u64.to_le_bytes()));
        // A Core before 0.24 says nothing of it, and a reader of then leaves
        // it unread.
        let before = bytes.len() - (4 + 2 * (4 + 8) + 8);
        let plain = Sidebar { since: vec![], clock: 0, ..sidebar.clone() };
        assert_eq!(Sidebar::read(&mut Reader(&bytes[5..before])), Some(plain.clone()));
        assert_eq!(read_as_0_18(&bytes[5..]), Some(Sidebar { talks: vec![], ..plain }));
        // A count that the bytes cannot hold is no Sidebar.
        let mut torn = bytes[5..before].to_vec();
        torn.extend(9u32.to_le_bytes());
        assert_eq!(Sidebar::read(&mut Reader(&torn)), None);
        // Told by a clock an hour behind: a minute ago is a minute ago.
        let here = sidebar.by_clock(8660);
        assert_eq!((here.since, here.clock), (vec![(3, 8600), (4, 8000)], 8660));
    }

    #[test]
    fn the_profile_an_agent_was_started_through_outlives_the_core_and_a_reboot() {
        let mut layout = Layout::default();
        layout.add(1);
        layout.add(2);
        layout.set_profile(2, "claude@work".into(), "--add-dir '/a b'".into());
        // With the arguments its start was given, and told to who lists it.
        assert_eq!(Layout::decode(&layout.encode()).unwrap().extras(2), "--add-dir '/a b'");
        assert_eq!(layout.sidebar().profiles, [(2, "claude@work".to_owned())]);
        let read = Layout::decode(&layout.encode()).unwrap();
        assert_eq!((read.profile(1), read.profile(2)), ("", "claude@work"));
        assert_eq!(Layout::decode(&layout.restorable().encode()).unwrap().profile(2), "claude@work");
        layout.remove(2);
        // Without any the bytes are those of before.
        assert_eq!(layout.profile(2), "");
        assert!(layout.encode()[4] < VERSION);
    }

    #[test]
    fn since_when_an_agent_is_as_it_is_outlives_the_core_and_goes_with_its_terminal() {
        let mut layout = Layout::default();
        layout.add(1);
        layout.add(2);
        assert!(!layout.stamp(1, None, 50) && layout.stamp(1, Some(Phase::Works), 100));
        // More of the same is no news.
        assert!(!layout.stamp(1, Some(Phase::Works), 160));
        assert!(layout.stamp(1, Some(Phase::Rests), 200));
        // One that was as it is before anybody looked tells no time.
        assert!(layout.stamp(2, Some(Phase::Asks), 0) && layout.stamped(2));
        assert_eq!(layout.sidebar().since, [(1, 200)]);
        let read = Layout::decode(&layout.encode()).unwrap();
        assert_eq!((read.sidebar().since, read.stamped(2)), (vec![(1, 200)], true));
        assert!(layout.stamp(2, None, 210) && !layout.stamped(2));
        layout.remove(1);
        assert!(!layout.stamped(1));
        // Without any the bytes are those of before.
        assert_eq!(Layout::decode(&layout.encode()).unwrap().sidebar().since, []);
        assert!(layout.encode()[4] < 14);
    }

    #[test]
    fn a_codex_is_followed_where_others_can_join_its_server_and_never_left_to_the_background() {
        let told = |argv: [&str; 3], depth| Resume { started: 1, depth, uid: crate::sys::uid(), time: 1, argv: argv.map(str::to_owned).to_vec(), cwd: "/w".into(), folder: String::new() };
        let mut layout = Layout::default();
        layout.add(1);
        let session = "019b7c1e-0000-7000-8000-000000000001";
        layout.set_resume(1, 10, told(["codex", "resume", session], 1));
        assert!(layout.talks().is_empty(), "nobody knows its server yet");
        assert_eq!(layout.joinable().iter().map(|(pid, _)| *pid).collect::<Vec<_>>(), [10]);
        layout.serves(10, true);
        assert_eq!(layout.conversation(1), Some(Conversation { agent: "codex", pid: 10, session: session.into(), folder: Some("/w".into()) }));
        assert_eq!(layout.talks(), [(1, session.to_owned())]);
        // Claude Code alone leaves its conversation to the background.
        assert_eq!(layout.teller(1), None);
        // The nearest to the Terminal's own program is the one it shows.
        let other = "8f0c1d2e-0000-4000-8000-000000000002";
        layout.set_resume(1, 12, told(["claude", "--resume", other], 2));
        assert_eq!(layout.talks(), [(1, session.to_owned())]);
        // A Core that takes over looks for the server again.
        let mut read = Layout::decode(&layout.encode()).unwrap();
        assert_eq!((read.joinable().len(), read.talks()), (1, vec![(1, other.to_owned())]));
        read.serves(10, true);
        assert_eq!(read.talks(), [(1, session.to_owned())]);
        layout.serves(10, false);
        assert_eq!(layout.talks(), [(1, other.to_owned())]);
        // An Antigravity is, too: the Core finds which it shows.
        layout.set_resume(1, 14, Resume { argv: crate::antigravity::resumed(session), time: 0, ..told(["", "", ""], 0) });
        assert_eq!((layout.joinable().len(), layout.talks()), (2, vec![(1, other.to_owned())]));
        layout.serves(14, true);
        assert_eq!(layout.conversation(1).map(|shown| (shown.agent, shown.pid, shown.session)), Some(("antigravity", 14, session.to_owned())));
    }

    /// What Claude Code leaves to the background goes on there under another
    /// name: for whoever has it open it is the one it was, also while the list
    /// of its sessions stands in the Terminal.
    #[test]
    fn a_conversation_left_to_the_background_keeps_its_name_until_another_is_opened_there() {
        let own = "8f0c1d2e-0000-4000-8000-000000000001";
        let told = Resume { started: 1, depth: 1, uid: crate::sys::uid(), time: 1, argv: ["claude", "--resume", own].map(str::to_owned).to_vec(), cwd: "/w".into(), folder: String::new() };
        let shows = |pid, session: &str| Some(Untold { pid, session: session.into(), folder: "/w".into() });
        let is = |layout: &Layout| (layout.conversation(1).map(|shown| (shown.pid, shown.session)), layout.talks(), layout.listed(1));
        let named = |name: &str| vec![(1, name.to_owned())];
        let mut layout = Layout::default();
        layout.add(1);
        layout.listing(1);
        assert_eq!(is(&layout), (None, vec![], false), "nothing told of one there");
        layout.set_resume(1, 10, told);
        assert_eq!(is(&layout), (Some((10, own.into())), named(own), false));
        // The list stands there, and it is not known yet where it goes on.
        layout.listing(1);
        assert_eq!((is(&layout), layout.shown_from_background(1)), ((Some((10, own.into())), named(own), true), None));
        layout.list(1, shows(20, "there"), true);
        assert_eq!((is(&layout), layout.shown_from_background(1)), ((Some((20, "there".into())), named(own), true), Some(20)));
        // Opened again, and left again.
        layout.leave(1, shows(20, "there"), true);
        assert_eq!(is(&layout), (Some((20, "there".into())), named(own), false));
        layout.listing(1);
        assert_eq!(is(&layout), (Some((20, "there".into())), named(own), true));
        // Another from the list goes by its own.
        layout.leave(1, shows(30, "other"), false);
        assert_eq!(is(&layout), (Some((30, "other".into())), named("other"), false));
        layout.listing(1);
        assert_eq!(is(&layout), (Some((30, "other".into())), named("other"), true));
        // None while it cannot be told which.
        layout.leave(1, None, false);
        assert_eq!(is(&layout), (None, vec![], false));
        // The one of another Terminal, opened from the list: this one keeps
        // its own, which it goes back to as from the list, and none once that
        // runs no more. Its list tells of no other's.
        layout.show_anothers(1, shows(20, "there"), "Burns".into());
        assert_eq!((is(&layout), layout.anothers(1)), ((Some((20, "there".into())), named(own), true), Some("Burns")));
        layout.listing(1);
        assert_eq!((is(&layout), layout.anothers(1)), ((Some((20, "there".into())), named(own), true), None));
        layout.show_anothers(1, None, String::new());
        assert_eq!((is(&layout), layout.anothers(1)), ((None, vec![], true), Some("")));
        layout.come_back(1);
        assert_eq!(layout.anothers(1), None);
        assert_eq!(is(&layout), (Some((10, own.into())), named(own), false));
        // With its process all of it is gone.
        layout.listing(1);
        layout.forget_resumes(10, |_| true);
        assert_eq!(is(&layout).1, vec![]);
    }

    /// The chat of a Pi stays its chat as a new conversation begins there: the
    /// Terminal goes from the one to the other, with none in between.
    #[test]
    fn a_new_conversation_of_a_pi_is_known_from_its_chat_before_anything_is_said_in_it() {
        let told = |argv: &[&str]| Resume { started: 1, depth: 1, uid: crate::sys::uid(), time: 1, argv: argv.iter().map(|&word| word.to_owned()).collect(), cwd: "/w".into(), folder: String::new() };
        let (old, new, next) = ("0197a4c2-0000-7000-8000-000000000001", "0197a4c2-0000-7000-8000-000000000002", "0197a4c2-0000-7000-8000-000000000003");
        let shows = |session: &str| Untold { pid: 10, session: session.into(), folder: "/w".into() };
        let mut layout = Layout::default();
        layout.add(1);
        layout.set_resume(1, 10, told(&["pi", "--session", old]));
        // Its chat tells of it as Pi leaves the old one, which it takes back
        // a moment later.
        layout.show_unsaid(1, shows(new));
        assert_eq!(layout.talks(), [(1, old.to_owned())]);
        layout.set_resume(1, 10, told(&[]));
        assert_eq!(layout.conversation(1), Some(Conversation { agent: "pi", pid: 10, session: new.into(), folder: Some("/w".into()) }));
        assert_eq!((layout.talks(), layout.held()), (vec![(1, new.to_owned())], vec![(1, "pi", new.to_owned(), 10)]));
        // With its first message Pi tells of it itself, and of what it goes
        // to next, or that it is none.
        layout.set_resume(1, 10, told(&["pi", "--session", new]));
        assert_eq!(layout.talks(), [(1, new.to_owned())]);
        layout.show_unsaid(1, shows(new));
        layout.set_resume(1, 10, told(&[]));
        assert!(layout.talks().is_empty(), "it told of this one itself");
        // It goes with Pi, and with the Terminal.
        layout.show_unsaid(1, shows(next));
        assert_eq!(layout.talks(), [(1, next.to_owned())]);
        layout.forget_resumes(10, |_| true);
        assert!(layout.talks().is_empty() && layout.conversation(1).is_none());
        layout.set_resume(1, 10, told(&[]));
        layout.show_unsaid(1, shows(next));
        layout.remove(1);
        assert!(layout.conversation(1).is_none());
    }

    #[test]
    fn every_conversation_a_terminal_holds_is_known_with_or_without_a_server() {
        let told = |argv: Vec<String>, depth| Resume { started: 1, depth, uid: crate::sys::uid(), time: 1, argv, cwd: "/w".into(), folder: String::new() };
        let words = |argv: [&str; 3]| argv.map(str::to_owned).to_vec();
        let (one, two, three) = ("019b7c1e-0000-7000-8000-000000000001", "8f0c1d2e-0000-4000-8000-000000000002", "8f0c1d2e-0000-4000-8000-000000000003");
        let mut layout = Layout::default();
        for id in 1..=4 {
            layout.add(id);
        }
        layout.set_resume(1, 10, told(words(["codex", "resume", one]), 1));
        layout.set_resume(2, 11, told(words(["claude", "--resume", two]), 1));
        layout.set_resume(3, 12, told(crate::antigravity::resumed(three), 1));
        // Another user's report, and a chat's, are not of a conversation
        // there.
        layout.set_resume(4, 13, Resume { uid: crate::sys::uid() + 1, ..told(words(["claude", "--resume", three]), 1) });
        layout.set_resume(4, 14, told(["/x/moonship", "chat", "--open", "0123456789abcdef0123456789abcdef"].map(str::to_owned).to_vec(), 1));
        assert!(layout.talks().iter().all(|(id, _)| *id == 2), "a Codex no server shows is not followed");
        // A Codex that tells nothing, found on its screen.
        layout.add(5);
        layout.show_untold(5, Some(Untold { pid: 15, session: one.replace("001", "005"), folder: "/w".into() }));
        assert_eq!(layout.held(), [(1, "codex", one.to_owned(), 10), (2, "claude", two.to_owned(), 11), (3, "antigravity", three.to_owned(), 12), (5, "codex", one.replace("001", "005"), 15)]);
        layout.serves(10, true);
        assert_eq!(layout.held().len(), 4, "once, shown and told");
    }

    #[test]
    fn a_long_branch_is_read_and_walked_without_recursing() {
        let mut layout = Layout::default();
        layout.add(1);
        for id in 2..=4096 {
            layout.add_helper(id, id - 1);
        }
        let read = Layout::decode(&layout.encode()).unwrap();
        assert_eq!(read.terminals(), (1..=4096).collect::<Vec<_>>());
        assert_eq!(read.helpers_of(1), (2..=4096).rev().collect::<Vec<_>>());
        assert_eq!(read.helpers.root(4096), 1);
    }

    /// Up to 0.16 a bot asked without an opener. What it left open is a
    /// conversation in its own Terminal, and nothing an inbox could show.
    #[test]
    fn a_bots_conversation_from_before_is_neither_in_an_inbox_nor_restored_as_a_shell() {
        use crate::consult::{Question, State, Turn};
        let turn = |terminal: u32, parent| Turn {
            id: format!("{terminal:032x}"), terminal, number: 1, depth: 1, user: true, unread: false,
            ran: true, history_shortened: false, answers: 0, state: State::NeedsInput, answer: "Which file?".into(),
            question: Question { parent, agent: "codex".into(), text: "Read it".into(), ..Default::default() },
        };
        let mut layout = Layout::default();
        (1..=3).for_each(|id| layout.add(id));
        layout.consultations.push(turn(2, 0), None);
        assert!(layout.consultations.overview().is_empty());
        assert_eq!(layout.sidebar().inbox_revision, 0);
        layout.consultations.push(turn(3, 1), None);
        assert_eq!(layout.consultations.overview().iter().map(|t| t.terminal).collect::<Vec<_>>(), [3]);
        assert_ne!(layout.sidebar().inbox_revision, 0);
        assert!(!layout.consultations.in_inbox(2) && layout.consultations.in_inbox(3));
        assert_eq!(layout.restorable().terminals(), [1, 3]);
        assert_eq!(layout.terminals(), [1, 2, 3]);
    }

    /// What a Helper's program tells of a conversation of its own is not what
    /// is said to the Helper: its Terminal is never followed as an agent's.
    #[test]
    fn a_helpers_terminal_is_never_named_as_one_an_agent_shows_its_conversation_in() {
        use crate::consult::{Question, State, Turn};
        let session = "8f0c1d2e-0000-4000-8000-000000000003";
        let mut layout = Layout::default();
        (1..=2).for_each(|id| layout.add(id));
        let argv = ["claude", "--resume", session].map(str::to_owned).to_vec();
        layout.set_resume(2, 11, Resume { started: 1, depth: 1, uid: crate::sys::uid(), time: 1, argv, cwd: "/w".into(), folder: String::new() });
        assert_eq!(layout.talks(), [(2, session.to_owned())]);
        layout.consultations.push(
            Turn {
                id: "a".repeat(32), terminal: 2, number: 1, depth: 1, user: false, unread: false, ran: true, history_shortened: false, answers: 0, state: State::Answered, answer: "Read.".into(),
                question: Question { parent: 1, agent: "reviewer".into(), text: "Read it".into(), ..Default::default() },
            },
            None,
        );
        assert!(layout.talks().is_empty());
    }

    /// One that has something in every part.
    fn full() -> Layout {
        let mut layout = Layout::default();
        (1..=7).for_each(|id| layout.add(id));
        layout.join(2, 1, Side::Right).unwrap();
        layout.join(3, 2, Side::Down).unwrap();
        layout.add_helper(8, 5);
        layout.pin(4, true).unwrap();
        for id in 1..=8 {
            layout.set_program(id, if id % 2 == 0 { "claude" } else { "zsh" }.into());
            layout.set_folder(id, format!("/home/ada/work {id}"));
            layout.workspaces.insert(id, format!("{id:032x}"));
            layout.set_token(id, format!("secret {id}"));
            layout.rename(id, &format!("The {id}th tab")).unwrap();
            layout.stamp(id, Some(Phase::Works), 1000 + u64::from(id));
        }
        let argv = |id: u32| ["claude".to_owned(), "--resume".into(), format!("8f0c1d2e-0000-4000-8000-{id:012}")].to_vec();
        for id in [2, 4, 6] {
            layout.set_resume(id, 100 + id as i32, Resume { started: 7, depth: 1, uid: 501, time: 9, argv: argv(id), cwd: "/home/ada".into(), folder: "/home/ada".into() });
            layout.set_profile(id, "claude@work".into(), "--model opus".into());
        }
        layout.judge(2, Some(vt::Status::Working));
        layout.judge(4, Some(vt::Status::Blocked));
        layout.infer_waiting(6, "It asks".into());
        layout.focus = Some(3);
        layout
    }

    /// These bytes are all there is of a person's tabs: none of them may cost
    /// them more than the one part it is of, whatever it is changed to.
    #[test]
    fn no_byte_of_a_layout_costs_a_tab_that_it_is_not_of() {
        let layout = full();
        let bytes = layout.encode();
        assert_eq!(Layout::read(&bytes), Some((layout.clone(), true)));
        let mut all = layout.terminals();
        all.sort_unstable();
        // The rows come first, and with them which Terminals there are.
        let rows = {
            let mut w = Writer::default();
            w.tag(8);
            layout.helpers.write_rows(&layout.rows, &mut w);
            w.finish().len()
        };
        for at in 5..bytes.len() {
            for with in [0, 1, b'\n', 0x7f, 0x80, 0xff, bytes[at].wrapping_add(1), bytes[at] ^ 0x20] {
                let mut odd = bytes.clone();
                odd[at] = with;
                let (read, whole) = Layout::read(&odd).unwrap_or_else(|| panic!("byte {at} as {with}"));
                let mut there = read.terminals();
                there.sort_unstable();
                assert!(there.windows(2).all(|pair| pair[0] < pair[1]), "byte {at} as {with}");
                assert!(at < rows || there == all, "byte {at} as {with}: {there:?}");
                // What is said to be whole is what would be written of it.
                assert!(!whole || Layout::read(&read.encode()) == Some((read.clone(), true)), "byte {at} as {with}");
            }
        }
        for end in 5..bytes.len() {
            let (read, whole) = Layout::read(&bytes[..end]).unwrap();
            assert!(!whole && (end < rows || read.terminals().len() == all.len()), "cut at {end}");
        }
    }

    #[test]
    fn what_cannot_be_is_left_out_alone() {
        let layout = full();
        let odd = |from: &str, to: &str| {
            let (mut bytes, from) = (layout.encode(), from.as_bytes());
            let at = bytes.windows(from.len()).position(|there| there == from).unwrap();
            bytes[at..at + from.len()].copy_from_slice(to.as_bytes());
            let (read, whole) = Layout::read(&bytes).unwrap();
            assert!(!whole, "{to:?}");
            read
        };
        let read = odd("The 3th tab", "\nhe 3th\ttab");
        assert_eq!((read.name(3), read.name(4)), ("he 3thtab", "The 4th tab"));
        assert_eq!(Layout { names: layout.names.clone(), ..read }, layout);
        let mut read = odd("/home/ada/work 5", "home//ada/work 5");
        assert_eq!((read.folder(5), read.folder(6)), (None, Some("/home/ada/work 6")));
        read.set_folder(5, "/home/ada/work 5".into());
        assert_eq!(read, layout);
        let mut read = odd("00000000000000000000000000000004", "0000000000000000000000000000000g");
        assert_eq!(read.workspaces.insert(4, format!("{:032x}", 4)), None);
        assert_eq!(read, layout);
        // A letter that is none, as a file system can leave one.
        let (mut bytes, name) = (layout.encode(), b"The 7th tab");
        let at = bytes.windows(name.len()).position(|there| there == name).unwrap();
        bytes[at] = 0xff;
        assert_eq!(Layout::decode(&bytes).unwrap().name(7), "\u{fffd}he 7th tab");
    }

    /// What is added is added at the end, so that going back to the version
    /// before costs nobody their tabs.
    #[test]
    fn of_a_later_version_what_is_known_is_read() {
        let layout = full();
        let mut bytes = layout.encode();
        (bytes[4], bytes[0]) = (VERSION + 1, bytes[0].wrapping_add(4));
        bytes.extend_from_slice(b"more");
        let len = (bytes.len() - 4) as u32;
        bytes[..4].copy_from_slice(&len.to_le_bytes());
        let (read, whole) = Layout::read(&bytes).unwrap();
        // No part is missing in what this version writes: it has none of a
        // signal's words here.
        assert_eq!((read.terminals(), read.name(8), read.profile(6)), (layout.terminals(), "The 8th tab", "claude@work"));
        assert!(!whole || read == layout);
    }

    #[test]
    fn splits_go_no_deeper_than_everybody_follows_and_deeper_ones_are_read() {
        let mut layout = Layout::default();
        layout.add(1);
        let side = |id: u32| if id.is_multiple_of(2) { Side::Right } else { Side::Down };
        let deep = (2..).find(|&id| {
            layout.add(id);
            let before = layout.clone();
            let joined = layout.join(id, id - 1, side(id));
            assert!(joined.is_ok() || layout == before);
            joined.is_err()
        });
        assert_eq!(deep, Some(DEEPEST as u32 + 2));
        assert_eq!(Layout::read(&layout.encode()), Some((layout.clone(), true)));
        // As 0.61 let a command make them.
        for id in DEEPEST as u32 + 2..=300 {
            if id > DEEPEST as u32 + 2 {
                layout.add(id);
            }
            layout.detach(id);
            layout.insert(id, id - 1, side(id));
        }
        assert_eq!(Layout::read(&layout.encode()), Some((layout.clone(), true)));
    }

    /// Up to 0.22 a window named the agents it opened, and for long such a name
    /// was taken for one of those. A person can choose it too.
    #[test]
    fn a_name_that_is_an_agents_too_stays() {
        let mut layout = Layout::default();
        for (id, (program, name)) in (1..).zip([("claude", "Claude Code"), ("codex", "Codex"), ("moonship", "Antigravity"), ("zsh", "Codex")]) {
            layout.add(id);
            layout.set_program(id, program.to_owned());
            layout.rename(id, name).unwrap();
        }
        assert_eq!(Layout::decode(&layout.encode()), Some(layout));
    }

    #[test]
    fn malformed_helper_links_never_become_a_branch() {
        for pairs in [&[(2, 2)][..], &[(2, 1), (1, 2)], &[(2, 1), (2, 1)], &[(3, 1)], &[(2, 0)]] {
            let mut w = Writer::default();
            w.tag(VERSION).u32(pairs.len() as u32);
            for &(id, parent) in pairs {
                w.u32(id).u32(parent);
            }
            let (mut rows, mut whole) = (vec![Node::Terminal(1), Node::Terminal(2)], true);
            let helpers = Helpers::read(&mut Reader(&w.finish()[5..]), &mut rows, &mut whole).unwrap();
            // What one of them says and can be stays, as 2 opened by 1 twice.
            let fits = usize::from(pairs.contains(&(2, 1)));
            assert_eq!((helpers.parents.len(), rows.len(), whole), (fits, 2 - fits, false), "{pairs:?}");
        }
    }
}
