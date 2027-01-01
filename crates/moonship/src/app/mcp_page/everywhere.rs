//! All computers at once: a row for each server, with a cell for each
//! computer that says whether it is there and how it stands, and that puts it
//! there or takes it away with a press. No row, no column and no tick does
//! anything by itself. The same cells stand under the head of a server's own
//! page, and the computers as ticks under the form that adds one. What goes
//! along with a server, and whether two computers have the same, is in
//! `mcp_list::elsewhere`.
use super::computer::{answer_of, came, found_by};
use super::*;
use crate::mcp_list::Server;
use crate::mcp_list::elsewhere::{self, Along, Beside, Print};
use crate::versions::and;
use std::sync::mpsc;

/// A cell, in points: its height, its mark, the room before that, after it and
/// at the end; and the room between two cells.
const CELL: f64 = 36.;
pub(super) const MARK: f64 = 14.;
pub(super) const BEFORE: f64 = 9.;
pub(super) const AFTER: f64 = 7.;
const GAP: f64 = 6.;
/// The least room a server's name has beside its cells; with less they go
/// under it. And the most a computer's name takes in a cell.
const NAME: f64 = 150.;
const TITLE: f64 = 130.;
/// How many servers are read whole at once to be compared.
const READS: usize = 4;
/// How many of its tools are named under the pointer.
const TOOLS: usize = 8;
const NONE: &str = "No MCP servers yet";
const READING: &str = "Reading the servers of your computers…";
const PUT: &str = "Put on All";
const TOO: &str = "Change It There, Too";
/// What a cell says under its computer's name where there is something to do.
const WORDS: [&str; 4] = ["Sign in", "Failed", "Different", "No key"];

/// How a server stands on a computer.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Cell {
    Empty,
    /// With as many tools.
    Works(usize),
    Untried,
    SignIn,
    EachSignsIn,
    /// Why, and what can be done about it.
    Failed(String),
    /// These are empty there.
    Lacks(String),
    /// Something else has its name there: what of it differs.
    Different(String),
    /// What goes on, as “being tried”.
    Going(&'static str),
    Away,
    /// Its Moonship has no such list yet.
    Older,
    /// Its list does not read, and why.
    Unread(String),
}

impl Cell {
    /// Whether the server is there.
    pub fn there(&self) -> bool {
        matches!(self, Cell::Works(_) | Cell::Untried | Cell::SignIn | Cell::EachSignsIn | Cell::Failed(_) | Cell::Lacks(_) | Cell::Different(_))
    }

    /// What it says under the computer's name.
    fn says(&self) -> &'static str {
        match self {
            Cell::SignIn => WORDS[0],
            Cell::Failed(_) => WORDS[1],
            Cell::Different(_) => WORDS[2],
            Cell::Lacks(_) => WORDS[3],
            _ => "",
        }
    }

    pub fn word(&self) -> &'static str {
        match self {
            Cell::Empty => "empty",
            Cell::Works(_) => "works",
            Cell::Untried => "untried",
            Cell::SignIn => "signin",
            Cell::EachSignsIn => "each",
            Cell::Failed(_) => "failed",
            Cell::Lacks(_) => "lacks",
            Cell::Different(_) => "different",
            Cell::Going(_) => "going",
            Cell::Away => "away",
            Cell::Older => "older",
            Cell::Unread(_) => "unread",
        }
    }
}

/// A computer as its cells have it: this one first, then as the tabs stand,
/// then those that are not connected.
pub(super) struct Column<'a> {
    name: &'a str,
    title: &'a str,
    /// None of one that was not connected while the page is shown.
    computer: Option<&'a Computer>,
}

/// What the page knows between its computers.
#[derive(Default)]
pub(super) struct Between {
    /// The first tab is shown: All Computers.
    pub all: bool,
    /// The saved computers that are not connected now, by name.
    absent: Vec<String>,
    prints: Vec<Printed>,
    reads: Vec<Read>,
    /// Servers that are read whole, on their way to other computers.
    carries: Vec<Carrying>,
    /// Those a person is to be asked about, and the one that is asked about.
    waits: Vec<Carried>,
    asked: Option<Carried>,
    /// What a computer refused: its name, the server's, and why.
    turned: Vec<(String, String, String)>,
}

/// What a computer's server was read as: `print` of the one that was told as
/// `seen`, none where it could not be read; and as it was `before` here.
struct Printed {
    computer: String,
    server: String,
    seen: Seen,
    print: Option<Print>,
    before: Vec<Print>,
}

impl Printed {
    /// The server is to be read anew, whatever is told of it.
    fn is_past(&mut self) {
        self.seen.0 = u32::MAX;
    }
}

/// What tells that a server is still the one that was read.
type Seen = (u32, String, bool, bool);

struct Read {
    computer: String,
    server: String,
    seen: Seen,
    answer: mpsc::Receiver<Result<Print, String>>,
}

/// Why a server goes to other computers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Errand {
    /// A press on a cell, or on Put on All.
    Put,
    /// Over another one of its name.
    Replace,
    /// It was changed here, and the others have it as it was.
    Change,
    /// The form that adds one was told of other computers.
    Form,
}

struct Carrying {
    kind: Errand,
    from: String,
    server: String,
    to: Vec<String>,
    answer: mpsc::Receiver<Result<Carried, String>>,
}

/// Servers on their way to other computers, whole, with their values: in
/// memory alone, till they are sent or a person said no.
struct Carried {
    kind: Errand,
    from: String,
    /// What the computer they come from is called in its network.
    called: Vec<String>,
    /// Each with the agents it is switched off for there.
    servers: Vec<(Server, Vec<String>)>,
    /// Where to, and what each of the servers is over there; and the computers
    /// where that could not be read, and why.
    to: Vec<(String, Vec<Option<Server>>)>,
    unread: Vec<(String, String)>,
}

impl Carried {
    /// What a person is told of, for all of them.
    fn along(&self) -> Vec<Along> {
        let each = |(at, (server, _)): (usize, &(Server, Vec<String>))| self.to.iter().filter_map(|(_, there)| Some(Along::of(server, there.get(at)?.as_ref(), &self.called))).reduce(Along::with).unwrap_or_default();
        self.servers.iter().enumerate().map(each).collect()
    }

    fn asks(&self) -> bool {
        self.kind == Errand::Replace || self.along().iter().any(Along::asks)
    }
}

/// How a server is told, for the one that was read to be known again.
fn seen_as(server: &told::Server) -> Seen {
    (server.revision, server.shown.clone(), server.headers, server.keyed)
}

fn same(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
}

impl McpPage {
    // --- What there is

    /// Settings tells which saved computers are not connected now.
    pub(super) fn are_absent(&mut self, absent: Vec<String>) {
        self.between.absent = absent;
    }

    /// The page is shown anew: what was read before may be another by now.
    pub(super) fn begin_between(&mut self) {
        self.between.prints.iter_mut().for_each(Printed::is_past);
        self.leave_all();
    }

    /// All computers are shown: what is added goes to this one.
    pub(super) fn show_all(&mut self) {
        self.between.turned.clear();
        self.between.all = true;
        self.tab = self.computers.iter().position(|computer| computer.name == "local").unwrap_or_default();
    }

    /// One of them is.
    pub(super) fn leave_all(&mut self) {
        self.between.turned.clear();
        self.between.all = false;
    }

    /// Nothing that a person was still to be asked about is kept.
    pub(super) fn leave_between(&mut self) {
        self.between.waits.clear();
        self.between.asked = None;
    }

    /// How many servers are being read to be compared.
    pub(super) fn compares(&self) -> usize {
        self.between.reads.len()
    }

    /// Whether a server is read to go to another computer.
    pub(super) fn goes_between(&self) -> bool {
        self.inside.is_some() && !self.between.carries.is_empty()
    }

    /// Whether the rows of all computers are what is shown.
    pub(super) fn all_shown(&self) -> bool {
        self.between.all && !self.forming()
    }

    pub(super) fn go_to_all(&mut self, waker: &Waker) {
        self.blur(waker);
        self.put_form_away();
        self.wants = None;
        self.show_all();
        (self.list_top, self.detail_top) = (0, 0);
        self.look(waker);
    }

    fn columns(&self) -> Vec<Column<'_>> {
        let mut all: Vec<Column> = self.computers.iter().map(|computer| Column { name: &computer.name, title: &computer.title, computer: Some(computer) }).collect();
        all.sort_by_key(|column| column.name != "local");
        let absent = self.between.absent.iter().filter(|name| !self.computers.iter().any(|computer| computer.name == **name));
        all.extend(absent.map(|name| Column { name, title: name, computer: None }));
        all
    }

    /// The computer of a cell, while it is connected and has a list.
    fn reached<'a>(&self, column: &Column<'a>) -> Option<(&'a Computer, &'a Told)> {
        let computer = column.computer.filter(|computer| computer.away.is_none() && !self.between.absent.contains(&computer.name))?;
        Some((computer, computer.told.as_ref().filter(|told| told.problem.is_empty())?))
    }

    fn named(&self, computer: &str) -> Option<&Computer> {
        self.computers.iter().find(|known| known.name == computer)
    }

    /// As a sentence names a computer: “this Mac”, or its name.
    fn place_of(&self, computer: &str) -> String {
        self.named(computer).map_or_else(|| computer.to_owned(), Computer::place)
    }

    pub(super) fn places_of(&self, computers: &[String]) -> Vec<String> {
        self.columns().iter().filter(|column| computers.iter().any(|name| name == column.name)).map(|column| self.place_of(column.name)).collect()
    }

    /// The servers of all computers, by name, each with what it is where it
    /// is first.
    fn servers(&self) -> Vec<(String, String)> {
        let mut all: Vec<(String, String)> = Vec::new();
        for (_, told) in self.columns().iter().filter_map(|column| self.reached(column)) {
            for server in &told.servers {
                if !all.iter().any(|(name, _)| same(name, &server.name)) {
                    all.push((server.name.clone(), server.shown.clone()));
                }
            }
        }
        all.sort_by_key(|(name, _)| name.to_lowercase());
        all
    }

    /// The computers that have a server and can be asked for it, by name.
    fn have(&self, server: &str) -> Vec<String> {
        self.columns().iter().filter(|column| self.reached(column).is_some_and(|(_, told)| told.server(server).is_some())).map(|column| column.name.to_owned()).collect()
    }

    fn print(&self, computer: &str, server: &str) -> Option<&Print> {
        let now = self.named(computer)?.server(server)?;
        self.between.prints.iter().find(|printed| printed.computer == computer && same(&printed.server, server) && printed.seen == seen_as(now))?.print.as_ref()
    }

    /// The computer whose page this is; none while all are shown.
    fn front(&self) -> Option<&str> {
        self.computer().filter(|_| !self.between.all).map(|computer| computer.name.as_str())
    }

    /// The computer that the others are told beside, and that a server is
    /// taken from: the one whose page this is, else the first that has it;
    /// one that lacks a value only where every other does, too.
    fn source(&self, server: &str) -> Option<String> {
        let mut have = self.have(server);
        if let Some(at) = self.front().and_then(|front| have.iter().position(|name| name == front)) {
            let front = have.remove(at);
            have.insert(0, front);
        }
        let lacks = |name: &String| self.print(name, server).map(Print::empty);
        have.iter().find(|name| lacks(name) == Some(0)).or(have.iter().find(|name| lacks(name).is_some())).or(have.first()).cloned()
    }

    fn beside(&self, server: &str, computer: &str) -> Option<(String, Beside)> {
        let source = self.source(server).filter(|source| source != computer)?;
        let beside = self.print(&source, server)?.beside(self.print(computer, server)?);
        Some((source, beside))
    }

    fn cell(&self, server: &str, column: &Column) -> Cell {
        let Some(computer) = column.computer else { return Cell::Away };
        if self.between.carries.iter().any(|carrying| same(&carrying.server, server) && carrying.to.iter().any(|name| name == column.name)) || computer.is_given(server) {
            return Cell::Going("being put there");
        }
        if computer.is_older() {
            return Cell::Older;
        }
        if computer.away.is_some() || self.between.absent.contains(&computer.name) {
            return Cell::Away;
        }
        let Some(told) = &computer.told else { return Cell::Going("being read") };
        if !told.problem.is_empty() {
            return Cell::Unread(computer.sentence(&told.problem));
        }
        let Some(known) = told.server(server) else { return Cell::Empty };
        if computer.removing(&known.name) {
            return Cell::Going("being removed");
        }
        if computer.tried_since(&known.name).is_some() {
            return Cell::Going("being tried");
        }
        match self.beside(server, column.name) {
            Some((_, Beside::Lacks(names))) => return Cell::Lacks(elsewhere::named(&names, known.address)),
            Some((source, Beside::Different(runs, names))) => {
                let of = self.place_of(&source);
                return Cell::Different(if runs || names.is_empty() { format!("is another one than {of}'s: {}", known.shown) } else { format!("has another {} than {of}'s", and(&names)) });
            }
            _ => {}
        }
        match told.standing(known) {
            Standing::Untried => Cell::Untried,
            Standing::Works(tools) => Cell::Works(tools),
            Standing::SignIn => Cell::SignIn,
            Standing::EachSignsIn => Cell::EachSignsIn,
            Standing::Failed | Standing::Unread => Cell::Failed(computer.failure(&known.why)),
        }
    }

    /// What a cell says, whole, and what more of it is said under the pointer.
    fn sentence(&self, server: &str, column: &Column, cell: &Cell) -> (String, String) {
        let place = self.place_of(column.name);
        let on = format!("{server} on {place}");
        let says = match cell {
            Cell::Empty => return (format!("{server} is not on {place}"), format!("{server} is not on {place}: put it there")),
            Cell::Works(0) => format!("{on}: works, no tools"),
            Cell::Works(1) => format!("{on}: works, 1 tool"),
            Cell::Works(tools) => format!("{on}: works, {tools} tools"),
            Cell::Untried => format!("{on}: not tried yet"),
            Cell::SignIn => format!("{on}: needs you to sign in"),
            Cell::EachSignsIn => format!("{on}: each agent signs in for itself"),
            Cell::Failed(why) => format!("{on} failed. {why}"),
            Cell::Lacks(what) => format!("{on} lacks {what}"),
            Cell::Different(how) => format!("{on} {how}"),
            Cell::Going(what) => format!("{on}: {what}"),
            Cell::Away => format!("{place} is not connected"),
            Cell::Older => format!("{place} needs a newer Moonship"),
            Cell::Unread(why) => why.clone(),
        };
        let tools: Vec<&str> = column.computer.and_then(|computer| computer.server(server)).filter(|_| matches!(cell, Cell::Works(_))).map(|server| server.tools.iter().map(|tool| tool.name.as_str()).collect()).unwrap_or_default();
        let tip = match tools.len() {
            0 => says.clone(),
            many if many > TOOLS => format!("{says}: {} and {} more", tools[..TOOLS].join(", "), many - TOOLS),
            _ => format!("{says}: {}", tools.join(", ")),
        };
        (says, tip)
    }

    // --- Where it is

    /// How wide each cell is: all of them one, so that they stand in columns,
    /// whatever they say now.
    fn cell_wide(&self, columns: &[Column], scale: f64) -> i32 {
        let px = |n: f64| (n * scale).round() as i32;
        let titles = columns.iter().map(|column| wide(Style::Entry, column.title, scale)).max().unwrap_or_default().min(px(TITLE));
        let words = WORDS.iter().map(|words| wide(Style::Message, words, scale)).max().unwrap_or_default();
        px(BEFORE + MARK + AFTER) + titles.max(words) + px(BEFORE)
    }

    /// The cells of `server` in lines of `line` from `x` and the column's
    /// height on, and Put on All after the last where it is missing somewhere.
    /// Gives back how high they are.
    fn lay_out_cells(&self, col: &mut Col, server: &str, columns: &[Column], (x, width, line): (i32, i32, usize)) -> i32 {
        let scale = col.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let place = |at: usize| Rect { x: x + (at % line) as i32 * (width + px(GAP)), y: col.y + (at / line) as i32 * px(CELL + GAP), width, height: px(CELL) };
        let mut last = Rect::default();
        let mut parts = Vec::new();
        let mut missing = false;
        for (at, column) in columns.iter().enumerate() {
            let cell = self.cell(server, column);
            missing |= cell == Cell::Empty;
            let (sentence, tip) = self.sentence(server, column, &cell);
            last = place(at);
            col.laid.tips.push((last, col.zone, tip));
            parts.push((Part::Cell { server: server.to_owned(), computer: column.name.to_owned(), title: column.title.to_owned(), says: cell.says(), cell, sentence }, last));
        }
        if missing {
            let put = look::small_wide(PUT, scale);
            let after = last.x + last.width + px(GAP);
            // After the last cell, or at the beginning of the next line.
            let mut r = Rect { x: after, y: last.y + (last.height - px(24.)) / 2, width: put, height: px(24.) };
            if after + put > col.x + col.width {
                last.y += px(CELL + GAP);
                r = Rect { x, y: last.y, ..r };
                last.height = px(24.);
            }
            parts.push((Part::Small(Spot::PutAll(server.to_owned()), PUT.into(), false), r));
        }
        let high = last.y + last.height - col.y;
        for (part, r) in parts {
            col.put(part, r);
        }
        high
    }

    /// What computers refused of `server`, each a line from `x` on.
    fn lay_out_turned(&self, col: &mut Col, server: &str, x: i32) {
        for (computer, _, why) in self.between.turned.iter().filter(|(_, of, _)| same(of, server)) {
            let title = self.named(computer).map_or(computer.as_str(), |computer| computer.title.as_str());
            col.y += col.px(4.);
            col.lines(x, col.x + col.width - x, &format!("{title}: {why}"), Style::Message, Ink::Red, 19.);
        }
    }

    /// The first tab: every server of every computer.
    pub(super) fn lay_out_everywhere(&self, body: Rect, scale: f64, laid: &mut Laid) {
        let px = |n: f64| (n * scale).round() as i32;
        let (columns, servers) = (self.columns(), self.servers());
        let older: Vec<&Column> = columns.iter().filter(|column| column.computer.is_some_and(Computer::is_older)).collect();
        let unread: Vec<String> = columns.iter().filter_map(|column| column.computer.filter(|computer| computer.away.is_none())).filter_map(|computer| Some(computer.sentence(&computer.told.as_ref()?.problem)).filter(|why| !why.is_empty())).collect();
        let reads = self.computers.iter().any(Computer::reading);
        if servers.is_empty() && older.is_empty() && unread.is_empty() {
            if reads {
                return lay_out_state(laid, body, "", READING, Vec::new(), scale);
            }
            return lay_out_state(laid, body, NONE, "Write a server once, and choose which of your computers have it.", vec![(Spot::FirstAdd, ADD.to_owned(), Kind::Plain)], scale);
        }
        laid.detail_view = Rect { y: body.y + px(1.), height: (body.height - px(2.)).max(0), ..body };
        let inner = Rect { x: body.x + px(20.), y: body.y + px(14.), width: (body.width - px(40.)).max(0), height: (body.height - px(14.)).max(0) };
        let mut col = Col::new(laid, inner, inner.y - self.detail_top, Zone::Detail, scale);
        for column in &older {
            let words = format!("{} needs a newer Moonship.", column.title);
            let (w, button) = (wide(Style::Quiet, &words, scale), look::small_wide("Update Moonship", scale));
            let mut r = Rect { x: col.x, y: col.y, width: w.min(col.width), height: px(24.) };
            col.put(Part::Words(words, Style::Quiet, Ink::Second), r);
            r.x += w + px(10.);
            if r.x + button > col.x + col.width {
                col.y += px(26.);
                r = Rect { x: col.x, y: col.y, ..r };
            }
            col.put(Part::Small(Spot::Update(column.name.to_owned()), "Update Moonship".into(), false), Rect { width: button, ..r });
            col.y += px(32.);
        }
        for why in &unread {
            col.words(why, Style::Quiet, Ink::Red, 20.);
            col.y += px(12.);
        }
        if !older.is_empty() || !unread.is_empty() {
            col.y += px(6.);
        }
        if servers.is_empty() {
            col.words(&if reads { READING.to_owned() } else { format!("{NONE}.") }, Style::Quiet, Ink::Third, 20.);
        }
        // All in one line at the right, or in as many as there is room for
        // beside the name; where that is one alone, under it.
        let (width, gap, count) = (self.cell_wide(&columns, scale), px(GAP), columns.len() as i32);
        let (name, least) = (px(TILE + 11.), px(TILE + 11. + NAME + 14.));
        let put = look::small_wide(PUT, scale);
        let whole = count * (width + gap) + put;
        let beside = (col.width - least + gap) / (width + gap);
        let (x, line, under) = match () {
            () if least + whole <= col.width => (col.x + col.width - whole, count, false),
            () if beside >= 2 => {
                let line = beside.min(count);
                (col.x + col.width - line * (width + gap) + gap, line, false)
            }
            () => (col.x + name, ((col.width - name + gap) / (width + gap)).max(1), true),
        };
        let grid = (x, width.min(col.x + col.width - x), line as usize);
        for (at, (server, line)) in servers.iter().enumerate() {
            if at > 0 {
                col.put(Part::Rule, Rect { x: col.x, y: col.y, width: col.width, height: px(1.).max(1) });
                col.y += px(9.);
            }
            let r = Rect { x: col.x, y: col.y, width: if under { col.width } else { x - px(14.) - col.x }, height: px(CELL) };
            let room = r.width - name;
            if [(Style::Quiet, server), (Style::Message, line)].iter().any(|(style, words)| wide(*style, words, scale) > room) {
                col.laid.tips.push((r, Zone::Detail, format!("{server} · {line}")));
            }
            col.put(Part::Name { server: server.clone(), line: line.clone() }, r);
            if under {
                col.y += px(CELL + GAP);
            }
            let high = self.lay_out_cells(&mut col, server, &columns, grid);
            col.y += high.max(if under { 0 } else { px(CELL) });
            let from = col.x + name;
            self.lay_out_turned(&mut col, server, from);
            col.y += px(8.);
        }
        col.y -= px(8.);
        col.end();
    }

    /// Under a server's own head: who has it as it was before it was changed
    /// here, and its cells.
    pub(super) fn lay_out_on(&self, col: &mut Col, server: &str) {
        if self.computers.len() < 2 {
            return;
        }
        let scale = col.scale;
        let px = |n: f64| (n * scale).round() as i32;
        if let Some(Cell::Lacks(what)) = self.front().and_then(|front| self.columns().into_iter().find(|column| column.name == front)).map(|column| self.cell(server, &column)) {
            col.words(&format!("It lacks {what} here. Write it below."), Style::Quiet, Ink::Orange, 20.);
            col.y += px(12.);
        }
        let were = self.places_of(&self.as_it_was(server));
        if !were.is_empty() {
            let words = format!("{} still {} it as it was.", and(&were), if were.len() == 1 { "has" } else { "have" });
            let button = look::small_wide(TOO, scale);
            let w = wide(Style::Quiet, &words, scale);
            let mut r = Rect { x: col.x + w + px(10.), y: col.y - px(2.), width: button, height: px(24.) };
            col.words(&words, Style::Quiet, Ink::Second, 20.);
            if r.x + button > col.x + col.width {
                r = Rect { x: col.x, y: col.y + px(2.), ..r };
                col.y += px(28.);
            }
            col.put(Part::Small(Spot::ChangeThere, TOO.into(), false), r);
            col.y += px(14.);
        }
        col.caption("On");
        let columns = self.columns();
        let width = self.cell_wide(&columns, scale).min(col.width);
        let line = ((col.width + px(GAP)) / (width + px(GAP))).max(1);
        col.y += self.lay_out_cells(col, server, &columns, (col.x, width, line as usize));
        self.lay_out_turned(col, server, col.x);
        col.y += px(20.);
    }

    /// Under the form's fields: the computers it goes to, each a tick.
    pub(super) fn lay_out_ticks(&self, col: &mut Col, form: &Form) {
        let columns: Vec<Column> = self.columns().into_iter().filter(|column| self.reached(column).is_some()).collect();
        if columns.len() < 2 {
            return;
        }
        let scale = col.scale;
        let px = |n: f64| (n * scale).round() as i32;
        col.y += px(4.);
        col.label("On");
        let (mut x, right) = (col.value_x, col.value_x + col.value_w);
        for column in columns {
            let w = (px(scale::CHECK + 8.) + wide(Style::Entry, column.title, scale)).min(col.value_w);
            if x > col.value_x && x + w > right {
                x = col.value_x;
                col.y += px(CONTROL);
            }
            col.put(Part::On { computer: column.name.to_owned(), title: column.title.to_owned(), on: form.on.iter().any(|name| name == column.name) }, Rect { x, y: col.y, width: w, height: px(CONTROL) });
            x += w + px(18.);
        }
        col.y += px(CONTROL + 4.);
    }

    /// The lists that the form's servers would go into.
    pub(super) fn form_goes_into(&self, form: &Form) -> Vec<(Option<String>, &Told)> {
        let own = self.computer().map(|computer| computer.name.as_str());
        form.on.iter().filter_map(|name| self.named(name)).filter_map(|computer| Some(((own != Some(&computer.name)).then(|| computer.title.clone()), computer.told.as_ref()?))).collect()
    }

    // --- Comparing

    /// Reads the servers that are on several computers whole, those that are
    /// looked at, a few at once, and again only what is told otherwise since.
    /// Whether any was read.
    pub(super) fn compare(&mut self, waker: &Waker) -> bool {
        let mut any = false;
        for at in (0..self.between.reads.len()).rev() {
            let Some(answer) = came(&self.between.reads[at].answer) else { continue };
            let Read { computer, server, seen, .. } = self.between.reads.remove(at);
            any = true;
            let print = answer.ok();
            match self.between.prints.iter_mut().find(|printed| printed.computer == computer && same(&printed.server, &server)) {
                Some(printed) => {
                    let old = std::mem::replace(&mut printed.print, print);
                    printed.seen = seen;
                    let new = printed.print.as_ref();
                    printed.before.extend(old.filter(|old| Some(old) != new));
                }
                None => self.between.prints.push(Printed { computer, server, seen, print, before: Vec::new() }),
            }
        }
        // One that went from a list and comes again begins to count anew: it
        // is another one, though it is told as the one before.
        for printed in &mut self.between.prints {
            if self.computers.iter().any(|computer| computer.name == printed.computer && computer.told.as_ref().is_some_and(|told| told.server(&printed.server).is_none())) {
                printed.is_past();
            }
        }
        if self.inside.is_none() || self.computers.len() < 2 || self.forming() {
            return any;
        }
        let looked: Vec<String> = match self.between.all {
            true => self.servers().into_iter().map(|(name, _)| name).collect(),
            false => self.computer().and_then(Computer::chosen_server).map(|server| server.name.clone()).into_iter().collect(),
        };
        let mut wanted = Vec::new();
        for server in looked {
            let have = self.have(&server);
            for computer in have.iter().filter(|_| have.len() > 1).filter_map(|name| self.named(name)) {
                let Some(told) = computer.server(&server).filter(|_| !computer.changing(&server)) else { continue };
                let seen = seen_as(told);
                let known = self.between.prints.iter().any(|printed| printed.computer == computer.name && same(&printed.server, &server) && printed.seen == seen);
                if !known && !self.between.reads.iter().any(|read| read.computer == computer.name && same(&read.server, &server)) {
                    wanted.push((computer.name.clone(), computer.connection.clone(), told.name.clone(), seen));
                }
            }
        }
        for (computer, connection, server, seen) in wanted.into_iter().take(READS.saturating_sub(self.between.reads.len())) {
            let name = server.clone();
            let answer = found_by(waker, move || whole(&connection, &name).map(|server| Print::of(&server)));
            self.between.reads.push(Read { computer, server, seen, answer });
        }
        any
    }

    /// The computers that have the server of the one looked at as it was
    /// before it was changed there.
    fn as_it_was(&self, server: &str) -> Vec<String> {
        let Some(front) = self.front() else { return Vec::new() };
        let Some(now) = self.print(front, server) else { return Vec::new() };
        let Some(known) = self.between.prints.iter().find(|printed| printed.computer == front && same(&printed.server, server)) else { return Vec::new() };
        self.have(server).into_iter().filter(|name| name != front && self.print(name, server).is_some_and(|print| print != now && known.before.contains(print))).collect()
    }

    // --- What a person does

    /// A press on a cell: it puts the server there, takes it away, or leads to
    /// what is to be done about it.
    pub(super) fn press_cell(&mut self, server: &str, computer: &str, waker: &Waker) -> Outcome {
        let columns = self.columns();
        let Some(column) = columns.iter().find(|column| column.name == computer) else { return Outcome::Stay };
        let cell = self.cell(server, column);
        let says = self.sentence(server, column, &cell).0;
        self.between.turned.retain(|(_, of, _)| !same(of, server));
        match cell {
            Cell::Empty => self.carry(Errand::Put, server, self.source(server), vec![computer.to_owned()], waker),
            Cell::Different(_) => self.carry(Errand::Replace, server, self.source(server), vec![computer.to_owned()], waker),
            Cell::Works(_) | Cell::Untried | Cell::EachSignsIn => return Outcome::Remove { computer: computer.to_owned(), server: server.to_owned(), also: Vec::new() },
            Cell::SignIn | Cell::Failed(_) | Cell::Lacks(_) => self.go_to_server(computer, server, waker),
            Cell::Unread(_) => {
                if let Some(at) = self.computers.iter().position(|known| known.name == computer) {
                    self.go_to_tab(at, waker);
                }
            }
            Cell::Away => return Outcome::Failed(format!("{says}.")),
            Cell::Older => return Outcome::Moonship(computer.to_owned()),
            Cell::Going(_) => {}
        }
        Outcome::Stay
    }

    /// The page of a server on a computer, at its sign-in where it asks for
    /// one.
    fn go_to_server(&mut self, computer: &str, server: &str, waker: &Waker) {
        let Some(at) = self.computers.iter().position(|known| known.name == computer) else { return };
        let Some(name) = self.computers[at].server(server).map(|server| server.name.clone()) else { return };
        self.go_to_tab(at, waker);
        self.choose(Pick::Server(name.clone()), waker);
        let told = self.computer().and_then(|computer| computer.told.as_ref());
        self.focus = told.and_then(|told| told.agents.iter().find(|agent| told.server(&name).is_some_and(|server| !told.unsigned(server, &agent.id).is_empty()))).map(|agent| Spot::SignIn(agent.id.clone()));
    }

    /// The page of a server, on the first computer that has it.
    pub(super) fn press_name(&mut self, server: &str, waker: &Waker) {
        if let Some(computer) = self.have(server).first().cloned() {
            self.go_to_server(&computer, server, waker);
        }
    }

    /// Put on All: on each that is connected and has none of its name.
    pub(super) fn put_on_all(&mut self, server: &str, waker: &Waker) {
        let to: Vec<String> = self.columns().iter().filter(|column| self.cell(server, column) == Cell::Empty).map(|column| column.name.to_owned()).collect();
        self.between.turned.retain(|(_, of, _)| !same(of, server));
        self.carry(Errand::Put, server, self.source(server), to, waker);
    }

    pub(super) fn change_there(&mut self, waker: &Waker) {
        let Some(server) = self.computer().and_then(Computer::chosen_server).map(|server| server.name.clone()) else { return };
        let to = self.as_it_was(&server);
        self.carry(Errand::Change, &server, self.front().map(str::to_owned), to, waker);
    }

    pub(super) fn press_on(&mut self, computer: &str) {
        if let Some(form) = self.computer_mut().filter(|computer| !computer.adding()).and_then(|computer| computer.form.as_mut()) {
            match form.on.iter().position(|name| name == computer) {
                Some(at) => _ = form.on.remove(at),
                None => form.on.push(computer.to_owned()),
            }
        }
    }

    /// The computers beside this one whose server a tick of Remove… takes
    /// away, too: not one that has something else of that name.
    pub(super) fn also_have(&self, server: &str, computer: &str) -> Vec<String> {
        let other = |name: &String| matches!(self.beside(server, name), Some((_, Beside::Different(..))));
        self.have(server).into_iter().filter(|name| name != computer && !other(name)).collect()
    }

    /// The arrows go among the cells: left and right along a server's, from
    /// its name on, and up and down a computer's. Whether they did.
    pub(super) fn among_cells(&mut self, code: u16, laid: &Laid) -> bool {
        let (left, right, down, up) = (code == 0x7b, code == 0x7c, code == 0x7d, code == 0x7e);
        let on_cell = matches!(self.focus, Some(Spot::Cell(..)));
        if !(left || right || down || up) || !(self.all_shown() || on_cell && (left || right)) {
            return false;
        }
        // Each row from its name on; a server's own page has one without.
        let mut rows: Vec<Vec<Spot>> = Vec::new();
        for (part, ..) in &laid.parts {
            match part {
                Part::Name { server, .. } => rows.push(vec![Spot::Name(server.clone())]),
                Part::Cell { server, computer, .. } => {
                    if rows.is_empty() {
                        rows.push(Vec::new());
                    }
                    if let Some(row) = rows.last_mut() {
                        row.push(Spot::Cell(server.clone(), computer.clone()));
                    }
                }
                _ => {}
            }
        }
        let at = rows.iter().enumerate().find_map(|(row, spots)| Some((row, spots.iter().position(|spot| Some(spot) == self.focus.as_ref())?)));
        let to = match at {
            None => (0, 0),
            Some((row, at)) if left => (row, at.saturating_sub(1)),
            Some((row, at)) if right => (row, at + 1),
            Some((row, at)) if up => (row.saturating_sub(1), at),
            Some((row, at)) => (row + 1, at),
        };
        if let Some(spot) = rows.get(to.0).and_then(|row| row.get(to.1)) {
            self.focus = Some(spot.clone());
        }
        true
    }

    // --- On its way

    /// Reads `server` whole on `from`, and what is there of its name on each
    /// of `to`; then it goes, or a person is asked about what goes along.
    fn carry(&mut self, kind: Errand, server: &str, from: Option<String>, to: Vec<String>, waker: &Waker) {
        let Some(from) = from.filter(|from| !to.is_empty() && !to.contains(from)) else { return };
        let Some((connection, off, name)) = self.named(&from).and_then(|computer| Some((computer.connection.clone(), elsewhere::off(computer.told.as_ref()?, computer.server(server)?), computer.server(server)?.name.clone()))) else { return };
        let there: Vec<(String, Connection, bool)> = to.iter().filter_map(|name| self.named(name)).map(|computer| (computer.name.clone(), computer.connection.clone(), computer.server(server).is_some())).collect();
        let source = from.clone();
        let answer = found_by(waker, move || {
            let server = whole(&connection, &name)?;
            let (mut to, mut unread) = (Vec::new(), Vec::new());
            for (computer, connection, has) in there {
                match has.then(|| whole(&connection, &name)).transpose() {
                    Ok(over) => to.push((computer, vec![over])),
                    Err(why) => unread.push((computer, why)),
                }
            }
            Ok(Carried { kind, called: elsewhere::called(&source), from: source, servers: vec![(server, off)], to, unread })
        });
        self.between.carries.push(Carrying { kind, from, server: server.to_owned(), to, answer });
    }

    /// The servers of the form, for the computers that are ticked in it.
    pub(super) fn add_everywhere(&mut self, servers: Vec<Server>, waker: &Waker) {
        let Some(computer) = self.computer() else { return };
        let (from, Some(form)) = (computer.name.clone(), &computer.form) else { return };
        let to: Vec<(String, Vec<Option<Server>>)> = form.on.iter().filter(|name| **name != from).map(|name| (name.clone(), vec![None; servers.len()])).collect();
        let called = if to.is_empty() { Vec::new() } else { elsewhere::called(&from) };
        let carried = Carried { kind: Errand::Form, from, called, servers: servers.into_iter().map(|server| (server, Vec::new())).collect(), to, unread: Vec::new() };
        if carried.asks() { self.between.waits.push(carried) } else { self.give(carried, true, waker) }
    }

    /// Takes in what was read to go to other computers. Whether any was.
    pub(super) fn take_carried(&mut self, waker: &Waker, outcomes: &mut Vec<Outcome>) -> bool {
        let mut any = false;
        for at in (0..self.between.carries.len()).rev() {
            let Some(answer) = came(&self.between.carries[at].answer) else { continue };
            let Carrying { from, server, kind, .. } = self.between.carries.remove(at);
            any = true;
            let mut carried = match answer {
                Ok(carried) => carried,
                Err(why) => {
                    self.turn(&from, &server, why, outcomes);
                    continue;
                }
            };
            for (computer, why) in std::mem::take(&mut carried.unread) {
                self.turn(&computer, &server, why, outcomes);
            }
            if kind == Errand::Change {
                // One that somebody changed there a moment ago stays.
                let before: Vec<Print> = self.between.prints.iter().filter(|printed| printed.computer == from && same(&printed.server, &server)).flat_map(|printed| printed.before.clone()).collect();
                let was = |there: &[Option<Server>]| there.iter().flatten().all(|there| before.contains(&Print::of(there)));
                let (go, stay): (Vec<_>, Vec<_>) = carried.to.into_iter().partition(|(_, there)| was(there));
                for (computer, _) in stay {
                    self.turn(&computer, &server, mcp_list::changed_elsewhere(&server), outcomes);
                }
                carried.to = go;
            }
            // What is alike by now has nothing to be told.
            let differs = |there: &[Option<Server>]| there.iter().zip(&carried.servers).any(|(there, (server, _))| there.as_ref().is_none_or(|there| !elsewhere::changes(server, there, true).members().is_empty()));
            carried.to.retain(|(_, there)| differs(there));
            if carried.kind == Errand::Replace && carried.to.iter().all(|(_, there)| there.iter().all(Option::is_none)) {
                carried.kind = Errand::Put;
            }
            match carried.asks() {
                _ if carried.to.is_empty() => {}
                false => self.give(carried, true, waker),
                // Nobody is asked on a page that is not there any more.
                true if self.inside.is_some() => self.between.waits.push(carried),
                true => {}
            }
        }
        any
    }

    /// They go, with their keys or without them.
    fn give(&mut self, carried: Carried, keys: bool, waker: &Waker) {
        let by_form = carried.kind == Errand::Form;
        if by_form {
            let servers: Vec<Server> = carried.servers.iter().map(|(server, _)| server.clone()).collect();
            let Some(computer) = self.computers.iter_mut().find(|computer| computer.name == carried.from) else { return };
            let Some(form) = &mut computer.form else { return };
            let own = form.on.contains(&carried.from);
            let others = carried.to.iter().filter(|(name, _)| *name != carried.from).flat_map(|(name, _)| std::iter::repeat_n(name.clone(), servers.len()));
            form.goes_to(own.then(|| carried.from.clone()).into_iter().chain(others).collect());
            if own {
                computer.change(Job::Add(computer::added(&servers)), waker);
            }
        }
        for (name, there) in carried.to {
            let Some(computer) = self.computers.iter_mut().find(|computer| computer.name == name) else { continue };
            for ((server, off), there) in carried.servers.iter().zip(there) {
                let (server, said, over) = match &there {
                    Some(there) => (there.name.clone(), elsewhere::changes(server, there, keys), Some(there.revision)),
                    None => (server.name.clone(), elsewhere::said(server, keys), None),
                };
                if !(over.is_some() && said.members().is_empty()) {
                    computer.change(Job::Put { server, said: said.text(), over, off: off.clone(), form: by_form }, waker);
                }
            }
        }
    }

    /// What became of a server on its way to `computer`, or of one that was to
    /// be taken away there.
    pub(super) fn went(&mut self, computer: &str, server: &str, form: bool, why: Option<String>, outcomes: &mut Vec<Outcome>) {
        if !form {
            if let Some(why) = why {
                self.turn(computer, server, why, outcomes);
            }
            return;
        }
        let title = self.named(computer).map_or(computer, |computer| computer.title.as_str());
        let why = why.map(|why| format!("{title}: {why}"));
        let of = self.computers.iter_mut().chain(&mut self.elsewhere).find(|known| known.form.as_ref().is_some_and(|form| form.waits_for(computer)));
        if let Some(of) = of
            && of.form.as_mut().is_some_and(|form| form.answered(computer, why))
        {
            of.form = None;
        }
    }

    /// A computer refused something of `server`: said beside its cells where
    /// they are seen, else by the window.
    fn turn(&mut self, computer: &str, server: &str, why: String, outcomes: &mut Vec<Outcome>) {
        // What it calls itself is its name here.
        let why = self.named(computer).map_or(why.clone(), |computer| computer.sentence(&why));
        let chosen = self.computer().and_then(Computer::chosen_server).is_some_and(|chosen| same(&chosen.name, server));
        if self.inside.is_some() && !self.forming() && (self.between.all || chosen) {
            self.between.turned.retain(|(of, name, _)| of != computer || !same(name, server));
            self.between.turned.push((computer.to_owned(), server.to_owned(), why));
        } else {
            let title = self.named(computer).map_or(computer, |computer| computer.title.as_str());
            outcomes.push(Outcome::Failed(format!("{title}: {why}")));
        }
    }

    // --- What is asked

    /// The question for a server that waits to go along, where there is one.
    /// One that was asked before and has no answer goes nowhere any more.
    pub(super) fn next_along(&mut self) -> Option<Question> {
        self.between.asked = None;
        let carried = (!self.between.waits.is_empty()).then(|| self.between.waits.remove(0))?;
        let question = self.along_question(&carried);
        self.between.asked = Some(carried);
        Some(question)
    }

    fn along_question(&self, carried: &Carried) -> Question {
        const WORDS: Words = Words { card: "mcp-along", cancel: "cancel", accept: "along" };
        let along = carried.along();
        let here = self.place_of(&carried.from);
        let there: Vec<String> = carried.to.iter().map(|(name, _)| self.place_of(name)).collect();
        let on = and(&there);
        let servers = and(&carried.servers.iter().map(|(server, _)| server.name.clone()).collect::<Vec<_>>());
        let keys: usize = along.iter().map(|along| along.keys.len()).sum();
        let (send, without) = if keys == 1 { ("Send It Along", "Without It") } else { ("Send Them Along", "Without Them") };
        let them = if carried.servers.len() == 1 { "It" } else { "Them" };
        let mut lines = Vec::new();
        let (title, accept) = match carried.kind {
            Errand::Replace => {
                let over = carried.servers.iter().zip(carried.to.iter().flat_map(|(_, there)| there));
                for ((server, _), other) in over.filter_map(|(server, there)| Some((server, there.as_ref()?))) {
                    let has = match Print::of(server).beside(&Print::of(other)) {
                        Beside::Different(false, names) => format!("{on} has {servers} with another {}.", and(&names)),
                        _ => format!("{on} has another {servers}: {}.", other.shown()),
                    };
                    lines.push((Tone::Lost, format!("{has} It goes, and {here}'s takes its place.")));
                }
                (format!("Replace {servers} on {on}?"), "Replace".to_owned())
            }
            Errand::Change => (format!("Change {servers} on {on}?"), if keys > 0 { send.to_owned() } else { "Change It There".to_owned() }),
            Errand::Put => (format!("Put {servers} on {on}?"), if keys > 0 { send.to_owned() } else { format!("Put {them} There") }),
            Errand::Form => (format!("Add {servers} on {on}{}?", if self.named(&carried.from).and_then(|computer| computer.form.as_ref()).is_some_and(|form| form.on.contains(&carried.from)) { ", too" } else { "" }), if keys > 0 { send.to_owned() } else { format!("Add {them}") }),
        };
        if keys > 0 {
            lines.push((Tone::Plain, elsewhere::keys_say(&along, &there)));
        }
        for along in &along {
            lines.extend(along.places_say(&here, &there).into_iter().map(|says| (Tone::Plain, says)));
        }
        let mut question = Question::new(WORDS, title, lines, &accept);
        if keys > 0 && along.iter().any(Along::is_more_than_keys) {
            question = question.with_other(without, "without");
        }
        // It comes a moment after the press, or a Return.
        question.unasked();
        question
    }

    pub(super) fn along_answered(&mut self, said: Said, waker: &Waker) {
        let Some(carried) = self.between.asked.take() else { return };
        match said {
            Said::Yes(_) => self.give(carried, true, waker),
            Said::Other => self.give(carried, false, waker),
            // Its values are gone with it.
            Said::No | Said::Nothing => {}
        }
    }
}

/// `name` of the list of `connection`'s computer, whole. Blocks.
fn whole(connection: &Connection, name: &str) -> Result<Server, String> {
    elsewhere::read(name, &mut |words| answer_of(connection, words))
}

/// What goes on between computers in a test of the page, which asks none.
#[cfg(test)]
impl McpPage {
    /// Reads what each computer has of `servers` as `of` says it.
    pub(super) fn reads_as(&mut self, server: &str, of: &[(&str, &Server)]) {
        for (computer, whole) in of {
            let Some(now) = self.named(computer).and_then(|computer| computer.server(server)) else { panic!("{computer} has no {server}") };
            let seen = seen_as(now);
            self.between.prints.push(Printed { computer: (*computer).to_owned(), server: server.to_owned(), seen, print: Some(Print::of(whole)), before: Vec::new() });
        }
    }

    pub(super) fn was(&mut self, computer: &str, server: &str, whole: &Server) {
        if let Some(printed) = self.between.prints.iter_mut().find(|printed| printed.computer == computer && printed.server == server) {
            printed.before.push(Print::of(whole));
        }
    }

    pub(super) fn refuses(&mut self, computer: &str, server: &str, why: &str) {
        self.between.turned.push((computer.to_owned(), server.to_owned(), why.to_owned()));
    }
}
