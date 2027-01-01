//! The Agents page as it is drawn, said and pressed: a section of
//! Settings, when its versions were read, Check Again, New Profile, "…" and
//! Update N Agents in its head, a tab for each computer under it, the
//! profiles of the chosen one on the left and what the chosen profile is on
//! the right, Duplicate… and Remove… in its head.
use super::super::{
    card::{self, Paint, tint},
    marks,
    glyphs::Style,
    page,
    icons::Icon,
    new_tab::{self, Profile, Told, Tone},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::visible,
    text_keys,
    look::{self as the, State as Face_},
    theme::{Rgb, Theme, scale as the_scale},
};
use super::environment::{self, Copied, DOTS, Half, Kept};
use super::{Act, Agents, Given, COPIED, COPIED_FOR, COPY, Control, End, FOLDER, MISSING, Pick, Section, UPDATE, UPDATING, access_offers, effort_offers, has_login, limits, model_label, sign_ins};
use crate::agents::Agent;
use crate::updates;
use crate::usage::Problem;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::time::{Duration, Instant};

mod elsewhere;
mod going;
mod set_up;
pub use elsewhere::{Elsewhere, is_the_makers, page_on};
use elsewhere::{At, Lacking, Laid};
pub use going::{Deed, LeftOut, Why, goes, offered};
use going::{Going, Printed};
pub(in crate::app) use going::{Marked, now_words};
pub use set_up::Set;

/// Sizes, in points, as the mock-up has them.
const WIDE: f64 = 900.;
/// What is said under a program's field.
const INSTALLED: &str = "Empty runs the one installed.";
/// The row of what an account's chats and Terminals may do unasked, called as
/// a task's is.
const MAY: &str = "What it may do";
const HIGH: f64 = 660.;
const MARGIN: f64 = 24.;
const LEAST: f64 = 560.;
const HEAD: f64 = 56.;
const LIST: f64 = 292.;
const LIST_LEAST: f64 = 220.;
/// The list where the sheet is narrower than `LEAST`: its tiles alone.
const LIST_TILES: f64 = 62.;
const ROW: f64 = 50.;
const ROW_GAP: f64 = 2.;
const TILE: f64 = 34.;
const SET: f64 = 36.;
/// How high a label is that stands over its control, and the least width a
/// control has beside one: the rows of the variables have two fields in it.
const LABEL: f64 = 20.;
const VALUE_LEAST: f64 = 200.;
const LIMIT: f64 = 30.;
const CONTROL: f64 = 28.;
const FIELD: f64 = 260.;

/// What a limit can be said by: what is left of it, or what is used.
const SHOWS: [&str; 2] = ["Left", "Used"];

/// What can be pressed, or hold the keys, on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Tab(usize),
    Refresh,
    UpdateAll,
    Row(Pick),
    /// The Sign in… at the end of a row.
    RowSignIn(String),
    Add,
    More,
    Update(String),
    Copy(String),
    SignIn(String),
    /// Its own sign-in, or the agent's usual one again.
    OwnLogin(String),
    SharedLogin(String),
    Field(Control),
    Select(Control),
    Remove(String),
    RemoveYes,
    RemoveNo,
    AddSave,
    AddCancel,
    /// The Program row's Change…, and Duplicate… at the foot.
    ChangeProgram,
    Duplicate(String),
    /// The Edit… of the MCP servers its agent is given.
    Servers,
    /// Of the row of a variable, by its place: its eye, its ×, and the two
    /// answers to the question the × of a key asks.
    Eye(usize),
    Unset(usize),
    KeyRemove(usize),
    KeyKeep(usize),
    /// + Add Variable, Paste .env… and what the paste asks.
    AddVariable,
    PasteEnv,
    PasteAdd,
    PasteCancel,
    /// Choose… beside a program's field: the system's panel.
    ChooseProgram,
    /// The form's agent, and whose sign-in it uses: `own` or a profile.
    FormAgent(Agent),
    FormSignIn(String),
    /// Choose… beside the folder of the form's sign-in: the system's panel.
    ChooseFolder,
    /// Since 0.29: a colour of a profile, by its hue, none for no mark; and
    /// the switch that shows it in pickers.
    Colour(Option<usize>),
    Pickers,
    /// What is said of a limit everywhere: what is left of it, or what is
    /// used.
    Shows(bool),
    /// Since 0.29, with no agent on the computer: Welcome's install rows,
    /// an agent's Install in a Terminal and the Copy after its line.
    Install(Agent),
    CopyLine(Agent),
    /// The chevron beside Update N Agents: one computer alone.
    UpdateWhere,
    /// Update Moonship, beside the line that says which computers have an
    /// older one: on these.
    Moonship(Vec<String>),
    /// Of an update that goes on or came to an end, by its tab and the
    /// number it has there; the × that puts them away; and what one
    /// printed, with its Copy and its ×.
    Going(Deed, usize, u32),
    Away,
    Printed,
    PrintedCopy,
    PrintedClose,
    /// Of the card that sets accounts up on another computer, and the line
    /// that leads to it.
    Elsewhere(At),
    /// Of how Moonship is set up in them.
    Set(Set),
}

impl Spot {
    /// As the seam names it, after `button agents-`.
    fn word(&self) -> &'static str {
        match self {
            Spot::Tab(_) => "tab",
            Spot::Refresh => "refresh",
            Spot::UpdateAll => "update-all",
            Spot::Row(_) => "row",
            Spot::RowSignIn(_) => "row-sign-in",
            Spot::Add => "add",
            Spot::More => "more",
            Spot::Update(_) => "update",
            Spot::Copy(_) => "copy",
            Spot::Install(_) => "install",
            Spot::CopyLine(_) => "copy-line",
            Spot::SignIn(_) => "sign-in",
            Spot::OwnLogin(_) => "own-login",
            Spot::SharedLogin(_) => "shared-login",
            Spot::Field(_) => "field",
            Spot::Select(_) => "select",
            Spot::Remove(_) => "remove",
            Spot::RemoveYes => "remove-yes",
            Spot::RemoveNo => "remove-no",
            Spot::AddSave => "form-add",
            Spot::AddCancel => "form-cancel",
            Spot::ChangeProgram => "change-program",
            Spot::Duplicate(_) => "duplicate",
            Spot::Servers => "servers",
            Spot::Eye(_) => "eye",
            Spot::Unset(_) => "unset",
            Spot::KeyRemove(_) => "key-remove",
            Spot::KeyKeep(_) => "key-keep",
            Spot::AddVariable => "add-variable",
            Spot::PasteEnv => "paste-env",
            Spot::PasteAdd => "paste-add",
            Spot::PasteCancel => "paste-cancel",
            Spot::ChooseProgram => "choose-program",
            Spot::FormAgent(_) => "new-agent",
            Spot::FormSignIn(_) => "new-sign-in",
            Spot::ChooseFolder => "choose-folder",
            Spot::Colour(_) => "colour",
            Spot::Pickers => "pickers",
            Spot::Shows(false) => "shows-left",
            Spot::Shows(true) => "shows-used",
            Spot::UpdateWhere => "update-where",
            Spot::Moonship(_) => "update-moonship",
            Spot::Going(deed, ..) => deed.word(),
            Spot::Away => "updates-away",
            Spot::Printed => "printed",
            Spot::PrintedCopy => "printed-copy",
            Spot::PrintedClose => "printed-close",
            Spot::Elsewhere(at) => at.word(),
            Spot::Set(set) => set.word(),
        }
    }

    /// Whether a press on it does something, for the pointer.
    fn pressable(&self) -> bool {
        !matches!(self, Spot::Field(_) | Spot::Printed | Spot::Elsewhere(At::Terminal))
    }
}

pub enum Outcome {
    Stay,
    Close,
    Refresh,
    /// The list's ⋯, under it.
    More(Rect),
    /// The models of the chosen account, and its efforts.
    Models(Rect),
    Efforts(Rect),
    /// What it may do unasked.
    Accesses(Rect),
    SignIn(usize, Box<Profile>),
    /// The system's panel, for the folder of the form's sign-in.
    ChooseFolder,
    /// The system's panel, for a program.
    ChooseProgram,
    /// The one picker, under the Fallback control, for the profile chosen.
    Fallback(Rect),
    /// Install in a Terminal, of an agent this computer has not.
    Install(Agent),
    /// Limits are to be said by what is used of them, or by what is left.
    Shows(bool),
    /// The menu of the row chosen, where the pointer is.
    Row,
    /// The computer's list of MCP servers.
    Servers,
    /// The Terminal of an update comes to the front, of the tab and with
    /// the number it has there.
    Answer(usize, u32),
    /// The computers accounts can go to, under the name of the one chosen;
    /// and a page opens in the person's own browser.
    Elsewhere(Rect),
    Page(String),
    /// The computers whose agents can be updated, one alone, under the
    /// chevron.
    Where(Rect),
    /// Moonship on these computers is brought up to date.
    Moonship(Vec<String>),
    /// What a button of how Moonship is set up does, on the computer of the
    /// tab.
    SetUp(Set),
}

/// Keys typed into a field of a profile while a change of it was on its
/// way, and the field they are for: a row's by the name it has then.
#[derive(Debug)]
pub struct Typed {
    section: usize,
    id: String,
    control: Control,
    row: Option<String>,
    keys: Vec<Typing>,
}

/// A key kept, or words typed or pasted.
#[derive(Debug)]
enum Typing {
    Key(window::Key),
    Text(String, bool),
}

/// The ink of words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Label,
    Secondary,
    Tertiary,
    Done,
    Blocked,
}

/// How a button looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Plain,
    Primary,
    Danger,
}

/// A part of the detail, or of its foot.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Tile(Option<Agent>, bool),
    /// The agent's name, and the account's in the secondary colour.
    Name(String, String),
    Words(String, Ink, Style),
    Caption(String),
    /// A window of the chosen account's reading, by its place.
    Window(usize),
    Label(String),
    /// The version at the top of the detail, and what is said of it.
    Version(String),
    State(String, Ink),
    Button(Spot, String, Look),
    Field(Control, String),
    Select(Control, String),
    /// A variable of a computer that changes none, by its name.
    Variable(String),
    /// Of the row of a variable, by its place: its eye, pressed or not; its
    /// ×; what its × asks.
    Eye(usize, bool),
    Cross(usize),
    Asks(usize),
    /// Saved, beside what its computer took.
    Saved(Kept),
    /// The form's agent with its tile, chosen or not.
    AgentChip(Agent, bool),
    /// A way to sign in: who, its title, what it does, and whether chosen.
    Choice(String, String, String, bool),
    Rule,
    /// A profile's colour to choose, by its hue, none for no mark, and
    /// whether it is the one it has.
    Swatch(Option<usize>, bool),
    /// A switch, on or off.
    Switch(Spot, bool),
    /// The ground of Left and Used, and each of the two: what is used, and
    /// whether it is the one said now.
    ShowsGround,
    Shows(bool, bool),
    /// The window's one empty state's icon and sentence, laid from the top
    /// of its rect.
    Empty(String),
    /// Welcome's install row of an agent, with its makers' line, and
    /// whether it has its button; its Copy, a part of its own.
    InstallRow(Agent, String, Option<&'static str>),
    CopyLine(Agent),
}

impl Part {
    fn spot(&self) -> Option<Spot> {
        match self {
            Part::Button(spot, ..) => Some(spot.clone()),
            Part::Field(control, _) => Some(Spot::Field(*control)),
            Part::Select(control, _) => Some(Spot::Select(*control)),
            Part::Eye(at, _) => Some(Spot::Eye(*at)),
            Part::Cross(at) => Some(Spot::Unset(*at)),
            Part::AgentChip(agent, _) => Some(Spot::FormAgent(*agent)),
            Part::Choice(who, ..) => Some(Spot::FormSignIn(who.clone())),
            Part::Swatch(hue, _) => Some(Spot::Colour(*hue)),
            Part::Switch(spot, _) => Some(spot.clone()),
            Part::Shows(used, _) => Some(Spot::Shows(*used)),
            Part::CopyLine(agent) => Some(Spot::CopyLine(*agent)),
            _ => None,
        }
    }
}

/// Where the parts of the page lie, in pixels.
pub struct Layout {
    pub sheet: Rect,
    head: Rect,
    /// Its part of Settings' head, and what each of its plain buttons is.
    page_head: page::HeadLaid,
    head_spots: Vec<Spot>,
    /// The tabs' ground, and each tab.
    tabs_box: Option<Rect>,
    tabs: Vec<(usize, Rect)>,
    body: Rect,
    /// The list's column, the part of it its rows scroll in, and how tall
    /// they all are.
    list: Rect,
    rows_view: Rect,
    rows: Vec<(Pick, Rect)>,
    /// The row of the profile the form makes, under its agent's last.
    making: Option<Rect>,
    rows_full: i32,
    /// The detail's column, the part of it that scrolls, its parts there,
    /// and its foot.
    detail: Rect,
    detail_view: Rect,
    parts: Vec<(Part, Rect)>,
    detail_full: i32,
    foot: Vec<(Part, Rect)>,
    /// A profile's head, at the detail's top: it stays as what is under
    /// it scrolls, as the foot does.
    top: Vec<(Part, Rect)>,
    /// For a computer of before profiles: its sentence, in the body.
    earlier: Option<Rect>,
    /// How the updates go, over the list; and what one printed, in its
    /// place.
    going: Going,
    printed: Option<Printed>,
    /// The card of accounts that go to another computer, in the list's
    /// place; and the line under the list that leads to it.
    elsewhere: Option<Laid>,
    lacking: Vec<Lacking>,
    /// Only tiles in the list.
    tiles: bool,
    scale: f64,
}

/// What the detail keeps where it is (`Agents::stand_still`): a control of
/// the profile chosen, or of the form over it, how far under the top of the
/// view it stands, in points, and whether the pointer or the keys are at it.
pub struct Stands {
    of: (Option<Pick>, bool),
    spot: Spot,
    y: f64,
    held: bool,
}

/// The detail's parts, how tall they are, and a profile's head: how many
/// of the first parts it is and how tall.
type Detail = (Vec<(Part, Rect)>, i32, Option<(usize, i32)>);

impl Layout {
    /// How far the detail can be scrolled, in points.
    fn detail_room(&self) -> f64 {
        f64::from((self.detail_full - (self.detail_view.height - (18. * self.scale) as i32)).max(0)) / self.scale
    }

    /// What can be pressed, in the order Tab goes through the detail's.
    fn spots(&self, page: &Agents) -> Vec<(Spot, Rect)> {
        let mut spots: Vec<(Spot, Rect)> = self.page_head.spots.parts.iter().filter_map(|&(part, r)| self.head_spot(part).map(|spot| (spot, r))).collect();
        spots.extend(self.tabs.iter().map(|&(at, r)| (Spot::Tab(at), r)));
        spots.extend(self.going.away.map(|r| (Spot::Away, r)));
        spots.extend(self.going.buttons.iter().map(|(spot, _, _, r)| (spot.clone(), *r)));
        if let Some(printed) = &self.printed {
            spots.extend([(Spot::PrintedCopy, printed.copy), (Spot::PrintedClose, printed.close), (Spot::Printed, printed.words)]);
        }
        spots.extend(self.elsewhere.iter().flat_map(Laid::spots));
        spots.extend(self.lacking.iter().filter_map(Lacking::spot));
        for (pick, r) in &self.rows {
            if let Pick::Profile(id) = pick
                && let Some(sign_in) = self.row_sign_in(page, id, *r)
            {
                spots.push((Spot::RowSignIn(id.clone()), sign_in));
            }
            spots.push((Spot::Row(pick.clone()), *r));
        }
        for (part, r) in self.top.iter().chain(&self.parts).chain(&self.foot) {
            if let Some(spot) = part.spot() {
                spots.push((spot, *r));
            }
        }
        spots
    }

    /// The spot at a pixel: in a column only where its part is in view.
    fn at(&self, page: &Agents, x: f64, y: f64) -> Option<Spot> {
        let in_view = |spot: &Spot, r: &Rect| {
            let view = match spot {
                Spot::Row(_) | Spot::RowSignIn(_) => self.rows_view,
                Spot::Going(..) => self.going.view,
                Spot::Elsewhere(_) => self.elsewhere.as_ref().and_then(|laid| laid.view_of(spot)).unwrap_or(self.sheet),
                _ if self.parts.iter().any(|(part, at)| at == r && part.spot().as_ref() == Some(spot)) => self.detail_view,
                _ => self.sheet,
            };
            r.contains(x, y) && view.contains(x, y)
        };
        let spots = self.spots(page);
        // A row's button before the row; an eye before the value it is in.
        let behind = |spot: &Spot| matches!(spot, Spot::Row(_) | Spot::Field(Control::EnvValue(_)));
        spots.iter().find(|(spot, r)| !behind(spot) && in_view(spot, r)).or_else(|| spots.iter().find(|(spot, r)| in_view(spot, r))).map(|(spot, _)| spot.clone())
    }

    fn rect(&self, page: &Agents, spot: &Spot) -> Option<Rect> {
        self.spots(page).into_iter().find(|(s, _)| s == spot).map(|(_, r)| r)
    }

    /// What a part of the head is: Check Again, New Profile, "…" or Update
    /// N Agents.
    fn head_spot(&self, part: page::Part) -> Option<Spot> {
        match part {
            page::Part::Plain(at) => self.head_spots.get(at).cloned(),
            page::Part::Main => Some(Spot::UpdateAll),
            page::Part::MainArrow => Some(Spot::UpdateWhere),
            page::Part::More => Some(Spot::More),
            _ => None,
        }
    }

    /// The head's part a spot is, to be lit.
    fn head_part(&self, spot: &Spot) -> Option<page::Part> {
        self.page_head.spots.parts.iter().map(|&(part, _)| part).find(|&part| self.head_spot(part).as_ref() == Some(spot))
    }

    /// Where a row's Sign in… stands, where its account is signed out.
    fn row_sign_in(&self, page: &Agents, id: &str, r: Rect) -> Option<Rect> {
        // In a list narrowed, the row's name keeps the room: the detail
        // has the button.
        if self.tiles || self.list.width < self.px(LIST) || !matches!(page.reading(id), Some(Told::Problem(Problem::SignedOut))) {
            return None;
        }
        let (w, h) = (self.button_wide("Sign In…"), self.px(24.));
        Some(Rect { x: r.x + r.width - self.px(10.) - w, y: r.y + (r.height - h) / 2, width: w, height: h })
    }

    fn px(&self, n: f64) -> i32 {
        (n * self.scale()).round() as i32
    }

    fn scale(&self) -> f64 {
        self.scale
    }

    fn button_wide(&self, words: &str) -> i32 {
        wide(Style::Entry, words, self.scale()) + self.px(22.)
    }
}

/// The servers an agent is given, as its row has room for them: the first
/// two and how many more, the first and how many more, or how many.
fn servers_in(names: &[String], fits: impl Fn(&str) -> bool) -> String {
    let some = page::names(names);
    let first = names.first().filter(|_| names.len() > 1).map(|first| format!("{first} and {} more", names.len() - 1));
    let many = if names.len() == 1 { "1 server".to_owned() } else { format!("{} servers", names.len()) };
    std::iter::once(some).chain(first).find(|words| fits(words)).unwrap_or(many)
}

/// When the login of a profile ends, where that is in its last days.
fn ends_soon(section: &Section, id: &str) -> Option<u64> {
    section.connection.login_ends(id).filter(|at| *at < crate::app::new_tab::now() + crate::usage::ends::LAST)
}

/// `words` in lines of `room`, at most `most`: broken after a sentence
/// where one ends, else between words; the last of them cut where the rest
/// does not fit.
fn lines_of(words: &str, style: Style, room: i32, most: usize, scale: f64) -> Vec<String> {
    let fits = |line: &str| wide(style, line, scale) <= room;
    let mut lines: Vec<String> = Vec::new();
    let sentences: Vec<&str> = words.split_inclusive(". ").map(str::trim_end).collect();
    for sentence in sentences {
        let full = lines.len() >= most.max(1);
        // The whole sentence on the line it would go on, or on a new one.
        if let Some(line) = lines.last_mut().filter(|line| full || fits(&format!("{line} {sentence}"))) {
            line.push(' ');
            line.push_str(sentence);
            continue;
        }
        for (at, word) in sentence.split(' ').enumerate() {
            let full = lines.len() >= most.max(1);
            match lines.last_mut().filter(|line| at > 0 && (full || fits(&format!("{line} {word}")))) {
                Some(line) => {
                    line.push(' ');
                    line.push_str(word);
                }
                None if full => {
                    if let Some(line) = lines.last_mut() {
                        line.push(' ');
                        line.push_str(word);
                    }
                }
                None => lines.push(word.to_owned()),
            }
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32
}

/// A row of a profile's settings in the detail `r` from `y` down: its label
/// beside its value, or over it where both begin at the same place; and
/// where its value goes.
fn set_row(parts: &mut Vec<(Part, Rect)>, y: &mut i32, label: &str, (r, label_w, value_x, value_w): (Rect, i32, i32, i32), scale: f64) -> Rect {
    let px = |n: f64| (n * scale).round() as i32;
    if !label.is_empty() {
        let over = value_x == r.x;
        let at = if over { Rect { y: *y + px(4.), height: px(LABEL), ..r } } else { Rect { y: *y, height: px(SET), ..r } };
        parts.push((Part::Label(label.to_owned()), Rect { width: label_w, ..at }));
        if over {
            *y += px(4. + LABEL);
        }
    }
    let row = Rect { x: value_x, y: *y, width: value_w, height: px(SET) };
    *y += px(SET);
    row
}

/// What Saved says beside a field its computer took, and how wide it
/// is with its tick: the same on every card.
use card::{SAVED, saved_wide};
/// What a value being typed in the detail says at its end.
const RETURN_SAVES: &str = "Return saves";

/// The folder a sign-in made by hand is in, as an example.
fn folder_example(agent: Agent) -> &'static str {
    match agent {
        Agent::Codex => "~/.codex-work",
        _ => "~/.claude-work",
    }
}

/// What a version shows at the top of the detail: the version, what is
/// said of it in its ink, and what can be done.
type Shown = (String, Option<(String, Ink)>, Option<(Spot, String)>);

/// What the page puts in Settings' head: when its versions were read, Check
/// Again, New Profile, "…" with its profiles file, and Update N Agents of
/// every computer, blue but while the form's Add Profile is, or an updater
/// asks something.
struct HeadWords {
    checked: Option<String>,
    add: bool,
    more: bool,
    update: Option<String>,
    /// More than one computer has some: a chevron offers one alone.
    places: bool,
    update_main: bool,
    /// It has no button at all.
    none: bool,
}

impl HeadWords {
    /// As they fit in the head at `r`: what is updated is said in fewer
    /// words before a button of the head goes under its "…".
    fn of(page: &Agents, r: Rect, scale: f64) -> HeadWords {
        let section = page.section();
        let (updates, places) = page.update_words();
        // The card of accounts for another computer has its own buttons.
        if page.is_elsewhere() {
            return HeadWords { checked: None, add: false, more: false, update: None, places: false, update_main: false, none: true };
        }
        let mut words = HeadWords {
            none: false,
            checked: section.and_then(Section::checked).map(|read| super::checked_words(read, limits::now())),
            // The form open is the new profile.
            add: page.adding.is_none() && section.is_some_and(|section| section.profiles.is_some() && section.no_agent().is_none() && !section.installed().is_empty()),
            more: section.is_some_and(|section| !section.file.is_empty()) || !page.elsewhere_head().is_empty(),
            update: None,
            places,
            update_main: page.update_look() == Look::Primary,
        };
        // Whether all has room beside it, and whether it has it itself.
        let mut fits = |said: &String| {
            words.update = Some(said.clone());
            let (buttons, _) = words.buttons();
            let bits = words.bits();
            let laid = page::head_at(r, &words.head(&buttons, &bits), scale);
            let whole = laid.spots.rect(page::Part::Main).is_none_or(|main| main.width >= the::button_wide(said, false, scale));
            (laid.folded.is_empty() && whole, whole)
        };
        // Which computers it is about is said only with room to spare.
        let least = usize::from(updates.len() > 1);
        let at = updates.iter().position(|said| fits(said).0).or_else(|| updates.iter().skip(least).position(|said| fits(said).1).map(|at| at + least));
        words.update = at.and_then(|at| updates.get(at)).or(updates.last()).cloned();
        words
    }

    /// Its plain buttons, and what each is.
    fn buttons(&self) -> (Vec<page::Button<'_>>, Vec<Spot>) {
        if self.none {
            return (Vec::new(), Vec::new());
        }
        let mut buttons = vec![page::Button::words("Check Again")];
        let mut spots = vec![Spot::Refresh];
        if self.add {
            buttons.push(page::Button { icon: Some(Icon::Plus), ..page::Button::words("New Profile") });
            spots.push(Spot::Add);
        }
        if let (Some(words), false) = (&self.update, self.update_main) {
            buttons.push(page::Button::words(words));
            spots.push(Spot::UpdateAll);
        }
        (buttons, spots)
    }

    fn bits(&self) -> Vec<page::Bit<'_>> {
        // Whole or not at all: "Checked 4…" says nothing.
        self.checked.iter().map(|words| page::Bit::new(words).tail()).collect()
    }

    fn head<'a>(&'a self, buttons: &'a [page::Button<'a>], bits: &'a [page::Bit<'a>]) -> page::Head<'a> {
        let main = self.update.as_deref().filter(|_| self.update_main).map(|words| page::Main { arrow: self.places, arrow_tip: "One Computer Alone", ..page::Main::new(words) });
        page::Head { state: bits, plain: buttons, main, more: self.more, ..page::Head::default() }
    }
}

fn version_parts(section: &Section, profile: &Profile) -> Shown {
    let end = section.end(profile);
    let id = || profile.id.clone();
    match end {
        End::Nothing => (String::new(), None, None),
        End::Version(installed) => {
            let current = section.connection.version(&profile.id).is_some_and(|told| told.state == "current");
            (installed, current.then(|| ("Up to date".to_owned(), Ink::Done)), None)
        }
        End::Behind { installed, newest, act } => {
            let button = match act {
                Some(Act::Update) => Some((Spot::Update(id()), UPDATE.to_owned())),
                Some(Act::Copy) => Some((Spot::Copy(id()), COPY.to_owned())),
                None => None,
            };
            (installed, Some((format!("{newest} is out"), Ink::Label)), button)
        }
        End::Updating(installed) => (installed, Some((UPDATING.to_owned(), Ink::Secondary)), None),
        End::Goes { installed, entry } => {
            let ink = match Marked::of(&entry.state) {
                Marked::Done => Ink::Done,
                Marked::Asks => Ink::Blocked,
                _ => Ink::Secondary,
            };
            (installed, Some((entry.short(), ink)), None)
        }
        End::Missing => (String::new(), Some((MISSING.to_owned(), Ink::Tertiary)), None),
    }
}

/// What is said of an update on a computer that does not keep it.
const EARLIER: &str = "The Moonship there is older: its updates open a Terminal.";

/// How an agent was installed, as the foot of the detail says it.
fn method_words(method: &str) -> &'static str {
    match method {
        "brew" => "installed with Homebrew",
        "npm" => "installed with npm",
        "nix" => "installed with Nix",
        "mise" => "installed with mise",
        "own" => "installed by its own installer",
        "app" => "installed as an app",
        _ => "",
    }
}

impl Agents {
    /// Update N Agents is the one filled button in sight, but while the
    /// form or the pasted variables, whose own main button is, stand open,
    /// or an updater asks something, whose Answer… is.
    fn update_look(&self) -> Look {
        if self.adding.is_some() || self.env_found().is_some() || self.one_asks() { Look::Plain } else { Look::Primary }
    }

    /// The reading of an account of the chosen computer.
    fn reading(&self, id: &str) -> Option<Told> {
        self.section()?.connection.reading(id)
    }

    /// What a row says under its name: its plan, or how it signs in, and
    /// its version.
    fn second_line(&self, section: &Section, pick: &Pick) -> String {
        let profile = match pick {
            Pick::Missing(agent) => return section.install(*agent).map_or_else(|| format!("Not installed on {}", section.place()), updates::Entry::short),
            Pick::Profile(id) => section.profile(id),
        };
        let Some(profile) = profile else { return String::new() };
        let how = match section.connection.reading(&profile.id) {
            Some(Told::Left(usage, _)) if usage.windows.is_empty() => "Its own key".to_owned(),
            Some(Told::Left(..)) if let Some(at) = ends_soon(section, &profile.id) => format!("Sign-in ends {}", crate::app::foot::day_of(at)),
            Some(Told::Left(usage, _)) => usage.plan.clone(),
            Some(Told::Problem(Problem::SignedOut)) => "Not signed in".to_owned(),
            Some(Told::Problem(Problem::Unsupported)) => "Its own key".to_owned(),
            _ => String::new(),
        };
        let version = section.end(profile).words();
        // One pickers leave out says so first.
        let hidden = if profile.hidden { "Hidden from pickers".to_owned() } else { String::new() };
        [hidden, how, version].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
    }

    /// A row's second line, then in fewer words for where the whole has
    /// no room: the version alone, then the installed one alone, as the
    /// row's dot tells there is a newer.
    fn second_lines(&self, section: &Section, pick: &Pick) -> Vec<String> {
        let mut lines = vec![self.second_line(section, pick)];
        match pick {
            Pick::Missing(agent) if section.install(*agent).is_some() => {}
            Pick::Missing(_) => lines.push("Not installed".to_owned()),
            Pick::Profile(id) => {
                let Some(profile) = section.profile(id) else { return lines };
                let end = section.end(profile);
                let version = end.words();
                // A sign-in that ends soon is said before the version.
                if let Some(at) = ends_soon(section, id).filter(|_| lines[0].starts_with("Sign-in ends ")) {
                    lines.extend([format!("Sign-in ends {}", crate::app::foot::day_of(at)), format!("Sign-in ends {}", crate::app::foot::short_day_of(at))]);
                    return lines;
                }
                // One left out of pickers keeps saying so before its plan.
                if profile.hidden {
                    if !version.is_empty() {
                        lines.push(format!("Hidden · {version}"));
                    }
                    lines.push("Hidden".to_owned());
                }
                if !version.is_empty() {
                    lines.push(version);
                }
                match end {
                    End::Behind { installed, .. } | End::Goes { installed, .. } if !installed.is_empty() => lines.push(installed),
                    _ => {}
                }
            }
        }
        lines
    }

    /// What stands at a row's end: what is left of the window its computer
    /// shows, in its tone, and the words of it, by what is used where the
    /// person chose that; the track alone while it is asked.
    fn row_left(&self, section: &Section, id: &str) -> Option<(f32, Tone, String)> {
        let told = section.connection.reading(id)?;
        let window = new_tab::shown_window(&told)?;
        let (left, tone) = new_tab::left_of(window);
        Some((left, tone, limits::said(window, self.used).0))
    }

    pub fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let (w, h) = (size.0 as i32, size.1 as i32);
        // 900 by 660, 24 points from the window's edges where it is
        // smaller; never under 560 wide while there is room for that.
        let room = w - 2 * px(MARGIN);
        let width = if room >= px(LEAST) { room.min(px(WIDE)) } else { (w - 2 * px(8.)).max(0) };
        let room = h - 2 * px(MARGIN);
        let height = if room >= px(360.) { room.min(px(HIGH)) } else { (h - 2 * px(8.)).max(0) };
        let x = (w - width) / 2;
        let mut y = ((h - height) / 2 - px(28.)).max(((h - height) / 2).min(px(MARGIN)));
        // Clear of the window's own buttons.
        if cfg!(target_os = "macos") && x < px(84.) {
            y = y.max(px(44.)).min((h - height).max(0));
        }
        // In Settings, its place there.
        let sheet = self.inside.map_or(Rect { x, y, width, height }, |place| place.area);
        let width = sheet.width;
        // In Settings the crumb's row is its head: when the versions were
        // read, Check Again, New Profile, "…", and Update N Agents.
        let mut head = Rect { height: self.inside.map_or(px(HEAD), |place| if self.is_elsewhere() && place.is_band() { 0 } else { place.head }), ..sheet };
        let count = self.sections.len();
        let head_rect = self.inside.map_or(head, |place| place.head_rect(scale));
        let words = HeadWords::of(self, head_rect, scale);
        let (buttons, head_spots) = words.buttons();
        let bits = words.bits();
        let page_head = page::head_at(head_rect, &words.head(&buttons, &bits), scale);
        // Its computers, on a line of their own under the head.
        let (mut tabs_box, mut tabs) = (None, Vec::new());
        if count > 1 && !self.is_elsewhere() {
            let tab_words: Vec<i32> = self.sections.iter().map(|s| wide(Style::Message, &s.titled(s.most_behind()), scale) + px(20.)).collect();
            let need: i32 = tab_words.iter().sum::<i32>() + px(4.);
            let (line_x, line_y, room) = (sheet.x + px(20.), head.y + head.height + px(4.), sheet.width - px(40.));
            head.height += px(36.);
            let share = if need <= room { None } else { Some((room - px(4.)) / count as i32) };
            let mut tx = line_x + px(2.);
            for (at, natural) in tab_words.iter().enumerate() {
                let width = share.map_or(*natural, |share| share.min(*natural));
                tabs.push((at, Rect { x: tx, y: line_y + px(2.), width, height: px(24.) }));
                tx += width;
            }
            tabs_box = Some(Rect { x: line_x, y: line_y, width: tx + px(2.) - line_x, height: px(28.) });
        }
        let section = self.section();
        let body = Rect { x: sheet.x, y: head.y + head.height + px(1.), width: sheet.width, height: (sheet.y + sheet.height - head.y - head.height - px(1.)).max(0) };
        // How the updates go stands over all of it.
        let going = if self.is_elsewhere() { Going::default() } else { self.lay_going(body, scale) };
        let body = Rect { y: body.y + going.rect.height, height: (body.height - going.rect.height).max(0), ..body };
        let tiles = width < px(LEAST);
        let list_w = if tiles { px(LIST_TILES) } else { crate::between(width - px(480.), px(LIST_LEAST), px(LIST)) };
        let mut layout = Layout {
            sheet,
            head,
            page_head,
            head_spots,
            tabs_box,
            tabs,
            body,
            list: Rect { width: list_w, ..body },
            rows_view: Rect::default(),
            rows: Vec::new(),
            making: None,
            rows_full: 0,
            detail: Rect { x: body.x + list_w + px(1.), width: body.width - list_w - px(1.), ..body },
            detail_view: Rect::default(),
            parts: Vec::new(),
            detail_full: 0,
            foot: Vec::new(),
            top: Vec::new(),
            earlier: None,
            going,
            printed: self.lay_printed(body, scale).filter(|_| !self.is_elsewhere()),
            elsewhere: self.lay_elsewhere(body, scale),
            lacking: Vec::new(),
            tiles,
            scale,
        };
        // What an update printed takes the place of the list and the detail,
        // and so do accounts that go to another computer.
        if layout.printed.is_some() || layout.elsewhere.is_some() {
            layout.list = Rect { width: 0, ..body };
            layout.detail = body;
            return layout;
        }
        let Some(section) = section else { return layout };
        if section.profiles.is_none() {
            layout.earlier = Some(Rect { x: body.x + px(22.), y: body.y + px(18.), width: body.width - px(44.), height: px(20.) });
            layout.list = Rect { width: 0, ..body };
            layout.detail = body;
            return layout;
        }
        // The list: its rows from the top; New Profile and "…" are in the
        // head.
        let list = layout.list;
        layout.lacking = if tiles { Vec::new() } else { self.lay_lacking(list, scale) };
        let foot = layout.lacking.last().map_or(px(8.), |lacking| list.y + list.height - lacking.top());
        layout.rows_view = Rect { x: list.x, y: list.y + px(8.), width: list.width, height: (list.height - px(8.) - foot).max(0) };
        let mut ry = layout.rows_view.y - (self.list_top * scale).round() as i32;
        let rows = self.rows();
        // The profile the form makes stands under its agent's last.
        let making = self.adding.as_ref().map(|adding| {
            let of = |pick: &Pick| matches!(pick, Pick::Profile(id) if section.profile(id).is_some_and(|profile| profile.agent == adding.agent));
            match rows.iter().rposition(of) {
                Some(at) => at + 1,
                None => rows.iter().position(|pick| matches!(pick, Pick::Missing(_))).unwrap_or(rows.len()),
            }
        });
        for (at, pick) in rows.into_iter().enumerate() {
            if making == Some(at) {
                layout.making = Some(Rect { x: list.x + px(8.), y: ry, width: list.width - px(16.), height: px(ROW) });
                ry += px(ROW + ROW_GAP);
            }
            layout.rows.push((pick, Rect { x: list.x + px(8.), y: ry, width: list.width - px(16.), height: px(ROW) }));
            ry += px(ROW + ROW_GAP);
        }
        if making.is_some() && layout.making.is_none() {
            layout.making = Some(Rect { x: list.x + px(8.), y: ry, width: list.width - px(16.), height: px(ROW) });
            ry += px(ROW + ROW_GAP);
        }
        layout.rows_full = ry + (self.list_top * scale).round() as i32 - layout.rows_view.y;
        // The detail: its foot at the bottom, what is above it scrolls.
        let detail = layout.detail;
        let inner = Rect { x: detail.x + px(22.), y: detail.y + px(18.), width: (detail.width - px(44.)).max(0), height: (detail.height - px(34.)).max(0) };
        let foot = self.detail_foot(section, Rect { x: inner.x, y: inner.y + inner.height - px(38.), width: inner.width, height: px(38.) }, scale);
        let bottom = foot.first().map_or(inner.y + inner.height, |(_, r)| r.y - px(8.));
        layout.foot = foot;
        layout.detail_view = Rect { x: detail.x, y: detail.y + px(1.), width: detail.width, height: (bottom - detail.y - px(1.)).max(0) };
        let top = inner.y - (self.detail_top * scale).round() as i32;
        let (mut parts, mut full, head) = self.detail_parts(section, Rect { y: top, ..inner }, scale);
        // A profile's head stays where it is, its jobs in reach as the
        // foot's were: what is under it scrolls in a view under it.
        if let Some((n, high)) = head {
            let by = inner.y - top;
            layout.top = parts.drain(..n.min(parts.len())).map(|(part, r)| (part, Rect { y: r.y + by, ..r })).collect();
            let under = inner.y + high;
            layout.detail_view = Rect { y: under, height: (bottom - under).max(0), ..layout.detail_view };
            full -= high;
        }
        layout.parts = parts;
        layout.detail_full = full;
        layout
    }

    /// The variables as rows, from `y` down, under the label Variables at
    /// `x`: over the first a caption for each column, then each its name
    /// and its value in two fields and an × in a column of its own, the
    /// value dotted with an eye where its name looks like a key's; what is
    /// refused of one, or what its × asks, under it; an empty row last, to
    /// type the next in; and the note. Where its computer changes none,
    /// their names, the values dotted.
    #[allow(clippy::too_many_arguments)]
    fn env_rows(&self, parts: &mut Vec<(Part, Rect)>, y: &mut i32, x: i32, label_w: i32, value_x: i32, value_w: i32, editable: bool, scale: f64) {
        let px = |n: f64| (n * scale).round() as i32;
        let gap = px(6.);
        let cross_w = if editable { px(26.) } else { 0 };
        // As the mock-up's, a third, or as wide as its longest name where
        // that is more, to near half.
        let widest = self.env.iter().map(|row| wide(Style::Mono, row.name.value.trim(), scale) + px(24.)).max().unwrap_or(0);
        let name_w = px(130.).max(value_w * 34 / 100).max(widest.min(value_w * 45 / 100)).min(value_w / 2);
        let field_w = (value_w - name_w - gap - if editable { gap + cross_w } else { 0 }).max(0);
        let value_left = value_x + name_w + gap;
        // Its fields say NAME and value: no caption over them.
        let over = value_x == x;
        parts.push((Part::Label("Variables".to_owned()), Rect { x, y: *y - px(4.), width: label_w, height: px(if over { LABEL } else { CONTROL + 8. }) }));
        if over {
            *y += px(LABEL);
        }
        // The row to type the next in stands where it is typed in, or where
        // there is none yet: + Add Variable brings it.
        let last = self.empty_row();
        let rows: Vec<(usize, &environment::Row)> = match editable {
            true => self.env.iter().enumerate().filter(|(at, _)| *at != last || self.empty_row_shown()).collect(),
            false => self.env.iter().enumerate().filter(|(_, row)| row.held.is_some()).collect(),
        };
        for (at, row) in rows {
            let line = Rect { x: value_x, y: *y, width: value_w, height: px(CONTROL) };
            let name_at = Rect { width: name_w, ..line };
            let value_at = Rect { x: value_left, width: field_w, ..line };
            let held = row.held.clone().unwrap_or_default();
            match (editable, self.name_editable(at)) {
                (true, true) => parts.push((Part::Field(Control::EnvName(environment::field_at(at)), "NAME".into()), name_at)),
                _ => parts.push((Part::Variable(held.clone()), name_at)),
            }
            parts.push((if editable { Part::Field(Control::EnvValue(environment::field_at(at)), "value".into()) } else { Part::Variable(String::new()) }, value_at));
            // At the value's end, inside it: Saved, then the eye.
            let mut end = value_at.x + value_at.width - px(4.);
            if let Some(open) = self.eye(at).filter(|_| editable) {
                let eye = Rect { x: end - px(24.), y: line.y + (line.height - px(24.)) / 2, width: px(24.), height: px(24.) };
                parts.push((Part::Eye(at, open), eye));
                end = eye.x - px(4.);
            }
            for half in [Half::Name, Half::Value] {
                let kept = Kept::Variable(held.clone(), half);
                if row.held.is_some() && self.is_saved(&kept) {
                    let field = if half == Half::Name { name_at } else { Rect { width: end - value_at.x, ..value_at } };
                    let w = saved_wide(scale);
                    parts.push((Part::Saved(kept), Rect { x: field.x + field.width - w - px(6.), width: w, ..field }));
                }
            }
            if editable && !(row.held.is_none() && at + 1 == self.env.len()) {
                parts.push((Part::Cross(at), Rect { x: value_x + value_w - cross_w, width: cross_w, ..line }));
            }
            *y += px(CONTROL) + gap;
            if self.env_removing == Some(at) {
                let (keep_w, remove_w) = (wide(Style::Entry, "Keep", scale) + px(22.), wide(Style::Entry, "Remove", scale) + px(22.));
                let ask_w = wide(Style::Note, "Remove this key?", scale);
                let right = value_x + value_w;
                let line = Rect { x: right - keep_w, y: *y - px(2.), width: keep_w, height: px(24.) };
                parts.push((Part::Asks(at), Rect { x: right - keep_w - remove_w - ask_w - px(14.), width: ask_w, ..line }));
                parts.push((Part::Button(Spot::KeyRemove(at), "Remove".to_owned(), Look::Danger), Rect { x: right - keep_w - remove_w - px(6.), width: remove_w, ..line }));
                parts.push((Part::Button(Spot::KeyKeep(at), "Keep".to_owned(), Look::Plain), line));
                *y += px(24. + 6.);
            } else if let Some(why) = &row.refused {
                let lines = lines_of(why, Style::Note, value_w, 5, scale);
                for (n, said) in lines.iter().enumerate() {
                    parts.push((Part::Words(said.clone(), Ink::Blocked, Style::Note), Rect { x: value_x, y: *y - px(3.) + px(16.) * n as i32, width: value_w, height: px(16.) }));
                }
                *y += px(16.) * lines.len() as i32 + px(2.);
            }
        }
        // What a paste left out, said under the rows.
        if self.env_left_out > 0 {
            let said = format!("The paste's other {} lines were left out: {} at most at once.", self.env_left_out, environment::MOST_PASTED);
            let lines = lines_of(&said, Style::Note, value_w, 2, scale);
            for (n, said) in lines.iter().enumerate() {
                parts.push((Part::Words(said.clone(), Ink::Blocked, Style::Note), Rect { x: value_x, y: *y - px(3.) + px(16.) * n as i32, width: value_w, height: px(16.) }));
            }
            *y += px(16.) * lines.len() as i32 + px(2.);
        }
        // + Add Variable and Paste .env…, under the rows.
        if editable {
            let (add, paste) = ("Add Variable", "Paste .env…");
            let add_w = wide(Style::Entry, add, scale) + px(22. + 21.);
            let paste_w = wide(Style::Entry, paste, scale) + px(22.);
            parts.push((Part::Button(Spot::AddVariable, format!("+ {add}"), Look::Plain), Rect { x: value_x, y: *y, width: add_w, height: px(CONTROL) }));
            let mut paste_x = value_x + add_w + gap;
            if paste_x + paste_w > value_x + value_w {
                paste_x = value_x;
                *y += px(CONTROL) + gap;
            }
            parts.push((Part::Button(Spot::PasteEnv, paste.to_owned(), Look::Plain), Rect { x: paste_x, y: *y, width: paste_w, height: px(CONTROL) }));
            *y += px(CONTROL) + gap;
        }
        // What Paste .env… found, to add or not.
        if let Some((found, left)) = self.env_found().filter(|_| editable) {
            let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
            let said = match found.len() {
                0 => "The clipboard holds no NAME=value lines. Copy the lines of a .env file, then press Paste .env… again.".to_owned(),
                n => {
                    let shown = names.iter().take(8).copied().collect::<Vec<_>>().join(", ");
                    let more = if n > 8 { format!(" and {} more", n - 8) } else { String::new() };
                    let out = if left > 0 { format!(" The other {left} lines are left out: {} at most at once.", environment::MOST_PASTED) } else { String::new() };
                    format!("Found {n} {} on the clipboard, to be added in plain text: {shown}{more}.{out}", if n == 1 { "variable" } else { "variables" })
                }
            };
            let lines = lines_of(&said, Style::Note, value_w, 4, scale);
            for (n, line) in lines.iter().enumerate() {
                parts.push((Part::Words(line.clone(), Ink::Secondary, Style::Note), Rect { x: value_x, y: *y - px(3.) + px(16.) * n as i32, width: value_w, height: px(16.) }));
            }
            *y += px(16.) * lines.len() as i32 + px(4.);
            let cancel = if found.is_empty() { "Close" } else { "Cancel" };
            let cancel_w = wide(Style::Entry, cancel, scale) + px(22.);
            let mut bx = value_x;
            if !found.is_empty() {
                let add = if found.len() == 1 { "Add 1 Variable".to_owned() } else { format!("Add {} Variables", found.len()) };
                let add_w = wide(Style::Entry, &add, scale) + px(22.);
                parts.push((Part::Button(Spot::PasteAdd, add, Look::Primary), Rect { x: bx, y: *y, width: add_w, height: px(CONTROL) }));
                bx += add_w + gap;
            }
            parts.push((Part::Button(Spot::PasteCancel, cancel.to_owned(), Look::Plain), Rect { x: bx, y: *y, width: cancel_w, height: px(CONTROL) }));
            *y += px(CONTROL) + gap;
        }
        // Those a test build locked, with no value here: said once.
        let unkept = if editable { self.unkept() } else { Vec::new() };
        if !unkept.is_empty() {
            let (was, has, them) = if unkept.len() == 1 { ("was", "has", "it") } else { ("were", "have", "them") };
            let said = format!("{} {was} locked by a test build and {has} no value here: give {them} again.", crate::versions::and(&unkept));
            let lines = lines_of(&said, Style::Note, value_w, 2, scale);
            for (n, line) in lines.iter().enumerate() {
                parts.push((Part::Words(line.clone(), Ink::Blocked, Style::Note), Rect { x: value_x, y: *y - px(3.) + px(16.) * n as i32, width: value_w, height: px(16.) }));
            }
            *y += px(16.) * lines.len() as i32 + px(4.);
        }
        // Values in plain text that look like keys: said as they are.
        let plain = if editable { self.plain_keys() } else { Vec::new() };
        if !plain.is_empty() {
            let said = format!("{} {} plain text in the profiles file, which agents can read.", crate::versions::and(&plain), if plain.len() == 1 { "is" } else { "are" });
            let lines = lines_of(&said, Style::Note, value_w, 2, scale);
            for (n, line) in lines.iter().enumerate() {
                // No failure: in the secondary ink.
                parts.push((Part::Words(line.clone(), Ink::Secondary, Style::Note), Rect { x: value_x, y: *y + px(6.) + px(16.) * n as i32, width: value_w, height: px(16.) }));
            }
            *y += px(16.) * lines.len() as i32 + px(8.) + gap;
        }
        if editable {
            let lines = lines_of(environment::NOTE, Style::Note, value_w, 6, scale);
            for (n, said) in lines.iter().enumerate() {
                parts.push((Part::Words(said.clone(), Ink::Tertiary, Style::Note), Rect { x: value_x, y: *y - px(3.) + px(16.) * n as i32, width: value_w, height: px(16.) }));
            }
            *y += px(16.) * lines.len() as i32;
        }
    }

    /// The detail's foot: over a rule, Duplicate… at the left, where its
    /// computer makes one like another, and Remove this profile at the
    /// right, for all but the agent's own.
    fn detail_foot(&self, section: &Section, r: Rect, scale: f64) -> Vec<(Part, Rect)> {
        let px = |n: f64| (n * scale).round() as i32;
        // The form's: where it is kept, or that its computer is of before,
        // Cancel, and the one main button.
        if let Some(adding) = &self.adding {
            let line = Rect { y: r.y + px(10.), height: px(CONTROL), ..r };
            // One of before signs in nothing once it is made.
            let main = if adding.own && has_login(adding.agent) && section.setup { "Add and Sign In…" } else { "Add Profile" };
            let (main_w, cancel_w) = (wide(Style::Tab, main, scale) + px(28.), wide(Style::Entry, "Cancel", scale) + px(22.));
            let main_at = Rect { x: line.x + line.width - main_w, width: main_w, ..line };
            let cancel_at = Rect { x: main_at.x - px(8.) - cancel_w, width: cancel_w, ..line };
            let room = (cancel_at.x - px(12.) - line.x).max(0);
            // Where the whole sentence does not fit, its first words.
            let place = section.place();
            let said = match section.setup {
                true => [format!("Kept on {place}: every window and phone starts it the same."), format!("Kept on {place}.")],
                false => [format!("{place} runs an older Moonship · update it to set a program, arguments and variables here"), format!("{place} runs an older Moonship.")],
            };
            let fits = |words: &String| wide(Style::Message, words, scale) <= room;
            // Where it has no room in one line, the older Moonship's whole
            // sentence takes two, broken at its dot.
            let two = match said[0].split_once(" · ") {
                Some((first, then)) if !section.setup => Some(vec![format!("{first} ·"), then.to_owned()]).filter(|lines| lines.iter().all(fits)),
                _ => None,
            };
            let lines = match adding.asked {
                true => vec!["Esc again leaves it, and what was typed.".to_owned()],
                false => match said.iter().find(|words| fits(words)) {
                    Some(words) if words == &said[0] || two.is_none() => vec![words.clone()],
                    _ => two.unwrap_or_default(),
                },
            };
            let ink = if adding.asked { Ink::Secondary } else { Ink::Tertiary };
            let mut parts = vec![(Part::Rule, Rect { height: px(1.).max(1), ..r })];
            let middle = line.y + line.height / 2;
            for (at, words) in lines.iter().enumerate() {
                let y = match lines.len() {
                    1 => line.y,
                    _ => middle - px(15.) + px(15.) * at as i32,
                };
                let height = if lines.len() == 1 { line.height } else { px(15.) };
                parts.push((Part::Words(words.clone(), ink, Style::Message), Rect { y, width: room, height, ..line }));
            }
            parts.push((Part::Button(Spot::AddCancel, "Cancel".to_owned(), Look::Plain), cancel_at));
            parts.push((Part::Button(Spot::AddSave, main.to_owned(), Look::Primary), main_at));
            return parts;
        }
        // A profile's Duplicate… and Remove… are in its head.
        Vec::new()
    }

    /// The detail of a computer with no agent: the window's one empty
    /// state, and under it Welcome's install rows of the agents it has not,
    /// in the middle of the pane where they fit.
    fn no_agent_parts(&self, section: &Section, r: Rect, none: &str, scale: f64) -> (Vec<(Part, Rect)>, i32) {
        use crate::app::welcome;
        let px = |n: f64| (n * scale).round() as i32;
        let mut parts: Vec<(Part, Rect)> = Vec::new();
        let width = r.width.min(px(560.));
        let x = r.x + (r.width - width) / 2;
        let mut y = r.y;
        let at = Rect { x, y, width, height: 0 };
        let empty = the::empty_at(at, none, None, scale);
        parts.push((Part::Empty(none.to_owned()), at));
        y = empty.lines.last().map_or(empty.icon.y + empty.icon.height, |(line, _)| line.y + line.height) + px(20.);
        for problem in &section.problems {
            for line in lines_of(problem, Style::Message, width, 3, scale) {
                parts.push((Part::Words(line, Ink::Blocked, Style::Message), Rect { x, y, width, height: px(18.) }));
                y += px(20.);
            }
        }
        // Install runs here only; another computer's rows have Copy alone.
        let here = !section.connection.remote();
        let words = welcome::install_button(section.keeps);
        let missing: Vec<Agent> = self.rows().into_iter().filter_map(|pick| match pick {
            Pick::Missing(agent) => Some(agent),
            Pick::Profile(_) => None,
        }).filter(|agent| welcome::catalogue::entry(*agent).is_some()).collect();
        for agent in &missing {
            let Some(entry) = welcome::catalogue::entry(*agent) else { continue };
            let line = entry.line();
            // One that is on its way is told over the list, with what can be
            // done about it.
            let words = here.then(|| if self.installs(*agent) { "Installing…" } else { words });
            let button_w = words.map_or(0, |words| welcome::install_button_wide(words, scale));
            let row = welcome::install_row_at(Rect { x, y, width, height: 0 }, &line, button_w, scale);
            parts.push((Part::InstallRow(*agent, line, words), row.row));
            parts.push((Part::CopyLine(*agent), row.copy));
            if let (Some(b), Some(words)) = (row.button, words) {
                parts.push((Part::Button(Spot::Install(*agent), words.to_owned(), Look::Plain), b));
            }
            y = row.row.y + row.row.height + px(8.);
        }
        if !missing.is_empty() {
            y += px(4.);
            for line in lines_of(&welcome::install_note(&missing, here, section.keeps, &section.place()), Style::Note, width, 5, scale) {
                parts.push((Part::Words(line, Ink::Tertiary, Style::Note), Rect { x, y, width, height: px(16.) }));
                y += px(17.);
            }
        }
        // In the middle of the pane where all of it fits, a little above.
        let high = y - r.y;
        let shift = ((r.height - high) * 2 / 5).max(0);
        for (_, at) in &mut parts {
            at.y += shift;
        }
        (parts, high + shift)
    }

    /// The parts of the detail from the top of `r`, how tall they are, and
    /// for a profile how many of the first are its head and how tall that
    /// is.
    fn detail_parts(&self, section: &Section, r: Rect, scale: f64) -> Detail {
        let px = |n: f64| (n * scale).round() as i32;
        let mut parts: Vec<(Part, Rect)> = Vec::new();
        let mut y = r.y;
        // 140 points, as the mock-up's; where a quarter of the detail is
        // less, as wide as its widest label while that is under a third.
        // Where that leaves a control no room, each label stands over its
        // control, which then has the whole width.
        let quarter = f64::from(r.width) / scale * 0.25;
        let label_w = if quarter >= 140. {
            px(140.)
        } else {
            let widest = ["Name", "Sign-in", "Program", "Model and effort", "Arguments", "MCP servers", "Environment", "Agent"].iter().map(|label| wide(Style::Quiet, label, scale)).max().unwrap_or(0);
            (widest + px(4.)).max(px(quarter.max(80.))).min(px((quarter * 4. / 3.).max(80.)))
        };
        let over = r.width - label_w - px(12.) < px(VALUE_LEAST);
        let (label_w, value_x) = if over { (r.width, r.x) } else { (label_w, r.x + label_w + px(12.)) };
        let value_w = (r.x + r.width - value_x).max(0);
        // A row of the account's settings: its label, and where its value
        // goes.
        let set = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, label: &str| -> Rect { set_row(parts, y, label, (r, label_w, value_x, value_w), scale) };
        let caption = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, words: String| {
            *y += px(16.);
            parts.push((Part::Caption(words), Rect { x: r.x, y: *y, width: r.width, height: px(14.) }));
            *y += px(14. + 4.);
        };
        let line = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, x: i32, words: String, ink: Ink| {
            let width = r.x + r.width - x;
            for words in lines_of(&words, Style::Message, width, 4, scale) {
                parts.push((Part::Words(words, ink, Style::Message), Rect { x, y: *y, width, height: px(18.) }));
                *y += px(20.);
            }
        };
        let centred = |row: Rect, w: i32, high: f64| Rect { x: row.x, y: row.y + (row.height - px(high)) / 2, width: w, height: px(high) };
        let button_w = |words: &str| wide(Style::Entry, words, scale) + px(22.);
        // Where a field has no sentence under it, its refusal stands beside
        // it, in the row; under it where it has no room there.
        let beside = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, row: Rect, after: i32, why: String| {
            let x = after + px(12.);
            let room = (row.x + row.width - x).max(0);
            if wide(Style::Note, &why, scale) <= room {
                parts.push((Part::Words(why, Ink::Blocked, Style::Note), Rect { x, width: room, ..row }));
                return;
            }
            for line in lines_of(&why, Style::Note, row.width, 4, scale) {
                parts.push((Part::Words(line, Ink::Blocked, Style::Note), Rect { x: row.x, y: *y - px(3.), width: row.width, height: px(16.) }));
                *y += px(16.);
            }
        };
        let top = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, agent: Option<Agent>, dim: bool, name: String, account: String, right: i32| {
            parts.push((Part::Tile(agent, dim), Rect { x: r.x, y: *y, width: px(TILE), height: px(TILE) }));
            let x = r.x + px(TILE + 12.);
            parts.push((Part::Name(name, account), Rect { x, y: *y, width: (right - px(12.) - x).max(0), height: px(TILE) }));
            *y += px(TILE + 6.);
        };
        // The form, on a computer of before without what it cannot take.
        if let Some(adding) = &self.adding {
            let setup = section.setup;
            top(&mut parts, &mut y, Some(adding.agent), false, "New profile".to_owned(), format!("on {}", section.place()), r.x + r.width);
            let refusal = self.form_refusal();
            let said = |control: Control| refusal.as_ref().filter(|(at, _)| *at == control).map(|(_, why)| section.said(why));
            // The quiet sentence under a field, on as many lines as it
            // needs up to two; a refusal of that field takes its lines while
            // it stands, so that no row moves but for a longer one.
            let note = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, words: &str, refused: Option<String>| {
                let lines = lines_of(words, Style::Note, value_w, 2, scale);
                let shown = match &refused {
                    Some(why) => lines_of(why, Style::Note, value_w, 4, scale).into_iter().map(|line| (line, Ink::Blocked)).collect::<Vec<_>>(),
                    None => lines.iter().map(|line| (line.clone(), Ink::Tertiary)).collect(),
                };
                let high = lines.len().max(shown.len()) as i32;
                for (at, (line, ink)) in shown.into_iter().enumerate() {
                    // Clear of a focused field's ring above it.
                    parts.push((Part::Words(line, ink, Style::Note), Rect { x: value_x, y: *y - px(3.) + px(16.) * at as i32, width: value_w, height: px(16.) }));
                }
                *y += px(15.) + px(16.) * (high - 1).max(0);
            };
            // The agents installed there, each with its tile.
            caption(&mut parts, &mut y, "Agent".to_owned());
            let (high, gap) = (px(32.), px(6.));
            let (mut x, mut row_y) = (r.x, y + px(2.));
            for agent in section.installed() {
                let w = px(7. + 18. + 8. + 11.) + wide(Style::Entry, agent.title(), scale);
                if x > r.x && x + w > r.x + r.width {
                    x = r.x;
                    row_y += high + gap;
                }
                parts.push((Part::AgentChip(agent, agent == adding.agent), Rect { x, y: row_y, width: w.min(r.width), height: high }));
                x += w + gap;
            }
            y = row_y + high + px(2.);
            // The profile: its name, whose sign-in, the program.
            caption(&mut parts, &mut y, "Profile".to_owned());
            let row = set(&mut parts, &mut y, "Name");
            let field = centred(row, row.width.min(px(FIELD)), CONTROL);
            parts.push((Part::Field(Control::Add, "Work".into()), field));
            if let Some(why) = said(Control::Add) {
                beside(&mut parts, &mut y, row, field.x + field.width, why);
            }
            let profiles = section.profiles.as_deref().unwrap_or_default();
            let own = has_login(adding.agent);
            // Each way to sign in says what it does: a row each with a round
            // mark, its title and a quiet line. Of before: the agent's usual
            // sign-in or one of its own, as ever.
            let mut entries: Vec<(String, String, String)> = Vec::new();
            if own {
                for (id, whose) in sign_ins(profiles, adding.agent).into_iter().filter(|(id, _)| setup || id == adding.agent.name()) {
                    let name = whose.trim_end_matches("'s").to_owned();
                    entries.push((id, format!("Share {whose} sign-in"), format!("The same account and plan as {name}. Nothing to sign in.")));
                }
                // Signed in as it is added, where its computer makes it whole
                // in one request (since 0.27): Add and Sign In… says so.
                let line = if section.setup { "An account and a plan of its own: Add and Sign In… opens it in a Terminal to sign in." } else { "An account and a plan of its own. It asks you to sign in at its first start." };
                entries.push(("own".to_owned(), "Sign in separately".to_owned(), line.to_owned()));
                if setup {
                    entries.push((FOLDER.to_owned(), "Use a folder that is signed in already…".to_owned(), format!("For a setup you made yourself, such as {}.", folder_example(adding.agent))));
                }
            }
            let row = set(&mut parts, &mut y, "Sign-in");
            if own {
                y = row.y;
                for (who, title, line) in entries {
                    let on = match who.as_str() {
                        "own" => adding.own,
                        FOLDER => adding.folder,
                        _ => !adding.own && !adding.folder && who == adding.sign_in,
                    };
                    let lines = lines_of(&line, Style::Note, value_w - px(42.), 2, scale).len() as i32;
                    let high = px(10. + 18. + 2. + 8.) + px(16.) * lines;
                    parts.push((Part::Choice(who.clone(), title, line, on), Rect { x: value_x - px(10.), y, width: value_w + px(10.), height: high }));
                    y += high + px(2.);
                    // The folder, under its row once chosen: typed, or on
                    // this computer chosen in the system's panel.
                    if who == FOLDER && adding.folder {
                        let whole = Rect { x: value_x + px(22.), y: y + px(2.), width: value_w - px(22.), height: px(CONTROL) };
                        let choose = (!section.connection.remote()).then(|| button_w("Choose…"));
                        let field = Rect { width: whole.width - choose.map_or(0, |w| w + px(8.)), ..whole };
                        parts.push((Part::Field(Control::NewHome, folder_example(adding.agent).into()), field));
                        if let Some(w) = choose {
                            parts.push((Part::Button(Spot::ChooseFolder, "Choose…".to_owned(), Look::Plain), Rect { x: whole.x + whole.width - w, width: w, ..whole }));
                        }
                        y += px(CONTROL + 8.);
                    }
                }
                y += px(4.);
                if let Some(why) = said(Control::Home).or_else(|| said(Control::NewHome)) {
                    note(&mut parts, &mut y, &why, Some(why.clone()));
                }
            } else {
                // One that signs in by itself, on a key, has no choice: the
                // row says so in the detail's words.
                parts.push((Part::Words(format!("As {} signs in by itself", adding.agent.title()), Ink::Label, Style::Quiet), row));
                note(&mut parts, &mut y, &format!("{} signs in with a key of its own: give it under Variables.", adding.agent.title()), said(Control::Home));
            }
            // What only a computer of 0.27 or later takes.
            if !setup {
                return (parts, y - r.y, None);
            }
            // Its program: empty for the one installed, whose path is its
            // placeholder.
            let installed = profiles
                .iter()
                .filter(|profile| profile.agent == adding.agent && profile.program.is_empty())
                .find_map(|profile| section.connection.version(&profile.id).map(|told| told.program).filter(|program| !program.is_empty()))
                .unwrap_or_default();
            let row = set(&mut parts, &mut y, "Program");
            let whole = centred(row, row.width, CONTROL);
            // Choose… beside it on this computer: the system's panel.
            let choose = (!section.connection.remote()).then(|| button_w("Choose…"));
            let field = Rect { width: whole.width - choose.map_or(0, |w| w + px(8.)), ..whole };
            parts.push((Part::Field(Control::NewProgram, the::fit_path(&section.shown(&installed), Style::Mono, field.width - px(20.), scale)), field));
            if let Some(w) = choose {
                parts.push((Part::Button(Spot::ChooseProgram, "Choose…".to_owned(), Look::Plain), Rect { x: whole.x + whole.width - w, width: w, ..whole }));
            }
            note(&mut parts, &mut y, INSTALLED, said(Control::NewProgram));
            // What it starts with, by the picker's rules.
            caption(&mut parts, &mut y, "Starts With".to_owned());
            let row = set(&mut parts, &mut y, "Model and effort");
            let models = section.connection.models(adding.agent.name());
            let listed = models.as_deref().map(Vec::as_slice);
            let model = model_label(listed, &adding.model);
            let model_w = crate::app::look::select_wide(&model, scale).min(row.width);
            let model_at = centred(row, model_w, CONTROL);
            parts.push((Part::Select(Control::NewModel, model), model_at));
            let mut after = model_at.x + model_w;
            let efforts = effort_offers(adding.agent, listed, &adding.model, &adding.effort);
            if efforts.len() > 1 {
                let effort = efforts.iter().find(|(_, holds, _)| *holds).map_or_else(|| "Default".to_owned(), |(label, ..)| label.clone());
                let effort_w = crate::app::look::select_wide(&effort, scale);
                parts.push((Part::Select(Control::NewEffort, effort), Rect { x: model_at.x + model_w + px(8.), width: effort_w, ..model_at }));
                after += px(8.) + effort_w;
            }
            if let Some(why) = said(Control::NewModel).or_else(|| said(Control::NewEffort)) {
                beside(&mut parts, &mut y, row, after, why);
            }
            if let Some((access, ..)) = access_offers(adding.agent, &adding.arguments.value).into_iter().find(|(_, holds, _)| *holds) {
                let row = set(&mut parts, &mut y, MAY);
                let wide = crate::app::look::select_wide(&access, scale).min(row.width);
                parts.push((Part::Select(Control::NewAccess, access), centred(row, wide, CONTROL)));
            }
            let row = set(&mut parts, &mut y, "Arguments");
            let example = match adding.agent {
                Agent::Claude => "e.g. --chrome",
                Agent::Codex => "e.g. --search",
                _ => "",
            };
            parts.push((Part::Field(Control::NewArguments, example.into()), centred(row, row.width, CONTROL)));
            note(&mut parts, &mut y, "Added to every start of this profile.", said(Control::NewArguments));
            y += px(10.);
            self.env_rows(&mut parts, &mut y, r.x, label_w, value_x, value_w, true, scale);
            if let Some(why) = said(Control::Variable) {
                note(&mut parts, &mut y, &why, Some(why.clone()));
            }
            return (parts, y - r.y, None);
        }
        if let Some(none) = section.no_agent() {
            let (parts, full) = self.no_agent_parts(section, r, &none, scale);
            return (parts, full, None);
        }
        let profile = match &self.chosen {
            Some(Pick::Missing(agent)) => {
                let state = Rect { x: r.x + r.width - wide(Style::Entry, MISSING, scale), y, width: wide(Style::Entry, MISSING, scale), height: px(TILE) };
                parts.push((Part::State(MISSING.to_owned(), Ink::Tertiary), state));
                top(&mut parts, &mut y, Some(*agent), true, agent.title().to_owned(), String::new(), state.x);
                y += px(10.);
                line(&mut parts, &mut y, r.x, format!("{} is not installed on {}.", agent.title(), section.place()), Ink::Secondary);
                return (parts, y - r.y, None);
            }
            Some(Pick::Profile(id)) => section.profile(id).cloned(),
            None => None,
        };
        let Some(profile) = profile else { return (parts, 0, None) };
        let own = !profile.id.contains('@');
        // The top: its tile, its name, under the name its version and
        // what is said of it; at the right Update or Copy where it is
        // behind, then Duplicate… and Remove….
        let (version, state, act) = if self.removing.is_some() { (String::new(), None, None) } else { version_parts(section, &profile) };
        let act = act.map(|(spot, words)| {
            let words = if matches!(spot, Spot::Copy(_)) && self.was_copied(&spot) { COPIED.to_owned() } else { words };
            (spot, words)
        });
        let mut jobs: Vec<(Spot, String)> = act.into_iter().collect();
        if self.removing.is_none() {
            if section.setup {
                jobs.push((Spot::Duplicate(profile.id.clone()), "Duplicate…".to_owned()));
            }
            if !own {
                jobs.push((Spot::Remove(profile.id.clone()), "Remove…".to_owned()));
            }
        }
        // Beside the name where that keeps its room, the profile's own with
        // the agent's; else on a line of their own under the top.
        let after = r.x + px(TILE + 12.);
        let jobs_w: i32 = jobs.iter().map(|(_, words)| button_w(words) + px(10.)).sum();
        let name_w = wide(Style::Dialog, profile.agent.title(), scale) + if profile.name.is_empty() { 0 } else { px(7.) + wide(Style::Task, &profile.name, scale) };
        let wrap = !jobs.is_empty() && after + crate::between(name_w, px(90.), px(170.)) + jobs_w > r.x + r.width;
        let jobs_y = if wrap { y + px(TILE + 8.) } else { y - px(3.) };
        let mut right = r.x + r.width;
        for (spot, words) in jobs.into_iter().rev() {
            let w = button_w(&words).min((right - r.x).max(0));
            parts.push((Part::Button(spot, words, Look::Plain), Rect { x: right - w, y: jobs_y, width: w, height: px(CONTROL) }));
            right -= w + px(10.);
        }
        let name_end = if wrap { r.x + r.width } else { right + px(10.) - px(12.) };
        parts.push((Part::Tile(Some(profile.agent), false), Rect { x: r.x, y, width: px(TILE), height: px(TILE) }));
        parts.push((Part::Name(profile.agent.title().to_owned(), profile.name.clone()), Rect { x: after, y: y - px(3.), width: (name_end - after).max(0), height: px(24.) }));
        // Where the line has no room for both, the version as the list
        // says it, `2.1.352 → 2.1.360`.
        let room = (name_end - after).max(0);
        let (mut version, mut state) = (version, state);
        let both = wide(Style::Entry, &version, scale) + state.as_ref().map_or(0, |(words, _)| px(10.) + wide(Style::Entry, words, scale));
        if both > room && matches!(section.end(&profile), End::Behind { .. }) {
            version = section.end(&profile).words();
            state = None;
        }
        let mut x = after;
        let under = |x: i32, w: i32| Rect { x, y: y + px(21.), width: w.min((after + room - x).max(0)), height: px(18.) };
        if !version.is_empty() {
            let w = wide(Style::Entry, &version, scale);
            parts.push((Part::Version(version), under(x, w)));
            x += w + px(10.);
        }
        if let Some((words, ink)) = state
            && x + wide(Style::Entry, &words, scale) <= after + room
        {
            let w = wide(Style::Entry, &words, scale);
            parts.push((Part::State(words, ink), under(x, w)));
        }
        y += px(TILE + 8.);
        if wrap {
            y += px(CONTROL + 8.);
        }
        // One of before 0.42.2 can only open a Terminal for it.
        if !section.keeps && self.removing.is_none() && matches!(section.end(&profile), End::Behind { act: Some(Act::Update), .. }) {
            for words in lines_of(EARLIER, Style::Note, r.width, 2, scale) {
                parts.push((Part::Words(words, Ink::Tertiary, Style::Note), Rect { x: r.x, y, width: r.width, height: px(16.) }));
                y += px(17.);
            }
            y += px(4.);
        }
        // Its head ends here: it stays as what follows scrolls.
        let head = Some((parts.len(), y - r.y));
        if let Some(id) = &self.removing {
            y += px(14.);
            parts.push((Part::Words(format!("Remove {}?", profile.title), Ink::Label, Style::Heading), Rect { x: r.x, y, width: r.width, height: px(22.) }));
            y += px(26.);
            line(&mut parts, &mut y, r.x, "Its lines go from the profiles file. A folder of its own sign-in stays.".to_owned(), Ink::Secondary);
            y += px(12.);
            let (yes_w, no_w) = (wide(Style::Tab, "Remove", scale) + px(28.), button_w("Cancel"));
            let yes = Rect { x: r.x + r.width - yes_w, y, width: yes_w, height: px(CONTROL) };
            parts.push((Part::Button(Spot::RemoveNo, "Cancel".to_owned(), Look::Plain), Rect { x: yes.x - px(8.) - no_w, width: no_w, ..yes }));
            parts.push((Part::Button(Spot::RemoveYes, "Remove".to_owned(), Look::Danger), yes));
            y += px(CONTROL);
            let _ = id;
            return (parts, y - r.y, head);
        }
        // What its plan has left, or why that is not shown.
        let told = section.connection.reading(&profile.id);
        let plan = match &told {
            Some(Told::Left(usage, _)) if !usage.windows.is_empty() && !usage.plan.is_empty() => format!("Limits · {} Plan", usage.plan),
            _ => "Limits".to_owned(),
        };
        caption(&mut parts, &mut y, plan);
        let sign_in = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, words: String| {
            let row = Rect { x: r.x, y: *y, width: r.width, height: px(LIMIT) };
            let w = button_w("Sign In…");
            parts.push((Part::Words(words, Ink::Secondary, Style::Entry), Rect { width: r.width - w - px(12.), ..row }));
            parts.push((Part::Button(Spot::SignIn(profile.id.clone()), "Sign In…".to_owned(), Look::Plain), Rect { x: r.x + r.width - w, y: row.y + (row.height - px(CONTROL)) / 2, width: w, height: px(CONTROL) }));
            *y += px(LIMIT);
        };
        let why = |words: &str| (Part::Words(words.to_owned(), Ink::Secondary, Style::Entry), Rect { x: r.x, y, width: r.width, height: px(LIMIT) });
        match &told {
            _ if self.finishing() && !matches!(told, Some(Told::Left(..))) => sign_in(&mut parts, &mut y, "Sign in to finish.".to_owned()),
            Some(Told::Left(usage, _)) if !usage.windows.is_empty() => {
                for at in 0..usage.windows.len() {
                    parts.push((Part::Window(at), Rect { x: r.x, y, width: r.width, height: px(LIMIT) }));
                    y += px(LIMIT);
                }
            }
            Some(Told::Left(..)) => {
                parts.push(why("It runs on its own key: there are no limits to show."));
                y += px(LIMIT);
            }
            Some(Told::Problem(Problem::SignedOut)) => sign_in(&mut parts, &mut y, "Not signed in.".to_owned()),
            Some(Told::Problem(Problem::Unsupported)) => {
                parts.push(why(&format!("It runs on its own key: {} tells no limits.", profile.agent.title())));
                y += px(LIMIT);
            }
            Some(Told::Problem(Problem::NotInstalled)) => {
                parts.push(why(&format!("{} is not installed on {}.", profile.agent.title(), section.place())));
                y += px(LIMIT);
            }
            Some(Told::Problem(Problem::Failed(failed))) => {
                parts.push(why(failed));
                y += px(LIMIT);
            }
            None if section.connection.asking_usage(&profile.id) => {
                parts.push(why("Asking what is left…"));
                y += px(LIMIT);
            }
            None => {
                parts.push(why("Nothing is read of its limits yet."));
                y += px(LIMIT);
            }
        }
        // How limits are said, here and wherever else they are.
        let row = set(&mut parts, &mut y, "Limits show");
        let (whole, each) = the::segments(&SHOWS, 0, row.y + row.height / 2, scale);
        parts.push((Part::ShowsGround, Rect { x: row.x, ..whole }));
        for (used, at) in [false, true].into_iter().zip(each) {
            parts.push((Part::Shows(used, used == self.used), Rect { x: at.x - whole.x + row.x, ..at }));
        }
        let (words, ink) = match &self.shows_refused {
            Some(why) => (why.as_str(), Ink::Blocked),
            None => ("For every profile, in the bar and its card too.", Ink::Tertiary),
        };
        for line in lines_of(words, Style::Note, value_w, 2, scale) {
            parts.push((Part::Words(line, ink, Style::Note), Rect { x: value_x, y, width: value_w, height: px(16.) }));
            y += px(16.);
        }
        // The profile: its name, how it signs in and what it runs.
        caption(&mut parts, &mut y, "Profile".to_owned());
        if !own {
            let row = set(&mut parts, &mut y, "Name");
            let field = centred(row, row.width.min(px(FIELD)), CONTROL);
            parts.push((Part::Field(Control::Name, "Work".into()), field));
            if let Some(why) = self.refusal(Control::Name) {
                beside(&mut parts, &mut y, row, field.x + field.width, section.said(why));
            } else if self.is_saved(&Kept::Field(Control::Name)) {
                parts.push((Part::Saved(Kept::Field(Control::Name)), Rect { x: field.x + field.width + px(12.), width: saved_wide(scale), ..row }));
            }
        }
        let title = profile.agent.title();
        // The sign-in it would otherwise share is that of the agent's own
        // account, by its name where it has one.
        let usual = section.profile(profile.agent.name()).filter(|usual| usual.id != profile.id && !usual.name.is_empty()).map_or(title, |usual| usual.name.as_str());
        // A folder that is another profile's is that one's sign-in.
        let whose = section.profile(&profile.sign_in).filter(|first| first.id != profile.id).map(|first| if first.name.is_empty() { first.agent.title() } else { first.name.as_str() });
        // Who is signed in, as the agent's program told it with its reading.
        let who = section.connection.account(&profile.id).filter(|who| !who.is_empty());
        // A variable of its environment that moves where it signs in: its
        // agent's own, which comes after its home, or HOME where it has none.
        let named = |name: &str| profile.environment.iter().any(|known| known == name);
        let variable = crate::profiles::home_variable(profile.agent).filter(|_| has_login(profile.agent));
        let moved_by = variable.filter(|name| named(name)).or_else(|| (variable.is_some() && profile.home.is_empty() && named("HOME")).then_some("HOME"));
        // Whether it signs in apart from every other, as its computer tells
        // it; by its home where the computer is of before and does not.
        let alone = match profile.sign_in.as_str() {
            "" => !profile.home.is_empty(),
            first => first == profile.id && !(own && profile.home.is_empty() && moved_by.is_none()),
        };
        let separate = has_login(profile.agent) && alone;
        let (words, short) = match () {
            _ if !has_login(profile.agent) => (format!("As {title} signs in by itself"), "By itself"),
            _ if separate => match &who {
                Some(who) => (format!("Signs in separately · {who}"), "Separately"),
                None => ("Signs in separately".to_owned(), "Separately"),
            },
            _ if let Some(whose) = whose => (format!("Shares {whose}'s sign-in"), "Shared"),
            _ if !own => (format!("Shares {usual}'s sign-in"), "Shared"),
            _ => (format!("As {title} signs in by itself"), "By itself"),
        };
        // The sentence; under it, side by side, Sign In Again… and the way
        // to its own sign-in or back to the usual one; then who is signed
        // in and the folder of its own sign-in.
        let row = set(&mut parts, &mut y, "Sign-in");
        // Where its limits already ask it to sign in, that is the one way.
        let offered = parts.iter().any(|(part, _)| matches!(part, Part::Button(Spot::SignIn(_), ..)));
        let again = (!offered).then_some("Sign In Again…");
        // As the computer holds it: a change on its way shows when it is
        // answered.
        let home = profile.home.clone();
        // Only a way that would change where it signs in: none where its
        // agent's variable moves it, as that comes after the home; back to
        // the usual one not where HOME would move it then.
        let second = match () {
            _ if !has_login(profile.agent) || moved_by.is_some_and(|name| name != "HOME") => None,
            _ if home.is_empty() => (!alone).then(|| (Spot::OwnLogin(profile.id.clone()), "Sign In Separately…".to_owned())),
            _ => (!named("HOME")).then(|| (Spot::SharedLogin(profile.id.clone()), format!("Share {usual}'s sign-in"))),
        };
        // The folder it signs in at: its home's, or what the variable that
        // moves it says, where its computer told that.
        let home = match moved_by {
            Some(name) => self.known_value(name).filter(|value| value.starts_with('/') || value.starts_with('~')).map(|value| match name {
                "HOME" => format!("{}/{}", value.trim_end_matches('/'), if profile.agent == crate::agents::Agent::Claude { ".claude" } else { ".codex" }),
                _ => value,
            }).unwrap_or_default(),
            None => home,
        };
        let end = r.x + r.width;
        // Where the sentence has no room, without who, who then standing
        // under it; else its first words.
        let room = (end - row.x).max(0);
        let fits = |words: &str| wide(Style::Quiet, words, scale) <= room;
        let (words, who_said) = match () {
            _ if fits(&words) => (words, true),
            _ if separate && fits("Signs in separately") => ("Signs in separately".to_owned(), false),
            _ => (short.to_owned(), false),
        };
        parts.push((Part::Words(words, Ink::Label, Style::Quiet), Rect { width: room, ..row }));
        if again.is_some() || second.is_some() {
            let mut row = set(&mut parts, &mut y, "");
            let mut x = row.x;
            let buttons = again.map(|again| (Spot::SignIn(profile.id.clone()), again.to_owned())).into_iter().chain(second);
            for (spot, words) in buttons {
                let w = button_w(&words).min(row.width);
                // One that has no room beside the other, under it.
                if x > row.x && x + w > row.x + row.width {
                    row = set(&mut parts, &mut y, "");
                    x = row.x;
                }
                parts.push((Part::Button(spot, words, Look::Plain), Rect { x, y: row.y + (row.height - px(CONTROL)) / 2, width: w, height: px(CONTROL) }));
                x += w + px(10.);
            }
        }
        // Who is signed in, where the sentence has not said it already.
        let shown_who = who.clone().filter(|_| !separate || !who_said);
        if shown_who.is_some() || moved_by.is_some() || !home.is_empty() {
            let row = set(&mut parts, &mut y, "");
            let end = r.x + r.width;
            // Quietly, who is signed in, as the agent's program told it
            // with its reading, what moves it there, then the folder.
            let mut x = row.x;
            // The folder's own name stays: the address is cut first.
            let folder = section.shown(&home);
            let least = match folder.rsplit('/').next().filter(|_| !home.is_empty()) {
                Some(name) => wide(Style::Code, &format!("…/{name}"), scale) + px(6.),
                None => 0,
            };
            // Where the sentence has not said it already, and where it does
            // not take the folder's name's room.
            if let Some(who) = shown_who
                && end - x - least > px(40.)
            {
                let words = if home.is_empty() && moved_by.is_none() { who } else { format!("{who} ·") };
                let w = wide(Style::Message, &words, scale).min(end - x - least);
                parts.push((Part::Words(words, Ink::Tertiary, Style::Message), Rect { x, width: w, ..row }));
                x += w + px(6.);
            }
            if let Some(name) = moved_by {
                let dot = if home.is_empty() { "" } else { " ·" };
                let long = format!("Set by {name} in its environment{dot}");
                let words = if end - x - least >= wide(Style::Message, &long, scale) { long } else { format!("Set by {name}{dot}") };
                let w = wide(Style::Message, &words, scale).min((end - x).max(0));
                parts.push((Part::Words(words, Ink::Tertiary, Style::Message), Rect { x, width: w, ..row }));
                x += w + px(6.);
            }
            if !home.is_empty() {
                let room = (end - x).max(0);
                if room >= least - px(6.) {
                    parts.push((Part::Words(the::fit_path(&folder, Style::Code, room, scale), Ink::Tertiary, Style::Code), Rect { x, width: room, ..row }));
                } else {
                    // Where the buttons leave no room for its own name, on
                    // a line of its own under them, as wide as the row.
                    let under = Rect { y, height: px(18.), ..row };
                    let room = (r.x + r.width - under.x).max(0);
                    parts.push((Part::Words(the::fit_path(&folder, Style::Code, room, scale), Ink::Tertiary, Style::Code), Rect { width: room, ..under }));
                    y += px(22.);
                }
            }
        }
        // When it ends, where its program told it: a login of a plan is made
        // anew about once a month, on each computer.
        if let Some(at) = section.connection.login_ends(&profile.id).filter(|_| matches!(section.connection.reading(&profile.id), Some(Told::Left(..)))) {
            let day = crate::app::foot::day_of(at);
            let (words, ink) = match ends_soon(section, &profile.id) {
                Some(_) => (format!("This sign-in ends on {day}. Sign in again before then."), Ink::Label),
                None => (format!("Signed in until {day}"), Ink::Tertiary),
            };
            for words in lines_of(&words, Style::Message, value_w, 2, scale) {
                parts.push((Part::Words(words, ink, Style::Message), Rect { x: value_x, y, width: value_w, height: px(18.) }));
                y += px(18.);
            }
            y += px(4.);
        }
        if let Some(why) = self.refusal(Control::Home) {
            line(&mut parts, &mut y, value_x, section.said(why), Ink::Blocked);
        }
        // The program it runs, how it was installed, and Change…, where its
        // computer takes one; while it is changed, a field holding it.
        let row = set(&mut parts, &mut y, "Program");
        let told = section.connection.version(&profile.id).filter(|_| section.versions);
        let installed = told.as_ref().map(|told| told.program.clone()).filter(|_| profile.program.is_empty()).unwrap_or_default();
        if self.changing {
            let whole = centred(row, row.width, CONTROL);
            let choose = (!section.connection.remote()).then(|| button_w("Choose…"));
            let field = Rect { width: whole.width - choose.map_or(0, |w| w + px(8.)), ..whole };
            parts.push((Part::Field(Control::Program, the::fit_path(&section.shown(&installed), Style::Mono, field.width - px(20.), scale)), field));
            if let Some(w) = choose {
                parts.push((Part::Button(Spot::ChooseProgram, "Choose…".to_owned(), Look::Plain), Rect { x: whole.x + whole.width - w, width: w, ..whole }));
            }
            // A refusal takes the sentence's line.
            let (words, ink) = match self.refusal(Control::Program) {
                Some(why) => (section.said(why), Ink::Blocked),
                None => (INSTALLED.to_owned(), Ink::Tertiary),
            };
            for line in lines_of(&words, Style::Note, value_w, 4, scale) {
                parts.push((Part::Words(line, ink, Style::Note), Rect { x: value_x, y: y - px(3.), width: value_w, height: px(16.) }));
                y += px(16.);
            }
            y -= px(1.);
        } else {
            let mut end = row.x + row.width;
            if section.setup {
                let w = button_w("Change…");
                parts.push((Part::Button(Spot::ChangeProgram, "Change…".to_owned(), Look::Plain), Rect { x: end - w, ..centred(row, w, CONTROL) }));
                end -= w + px(10.);
            }
            let path = section.shown(if profile.program.is_empty() { &installed } else { &profile.program });
            // A program of its own says what it found there: its agent's
            // version, as the heading does; Saved a moment once it is kept.
            let found = told.as_ref().filter(|told| !told.installed.is_empty()).map(|told| format!("{} {}", profile.agent.title(), told.installed));
            let how = match (&told, profile.program.is_empty()) {
                _ if self.is_saved(&Kept::Field(Control::Program)) => SAVED.to_owned(),
                (Some(told), true) => method_words(&told.method).to_owned(),
                (_, false) => found.unwrap_or_else(|| "its own".to_owned()),
                _ => String::new(),
            };
            let how = how.as_str();
            let room = (end - row.x).max(0);
            let how_w = if how.is_empty() { 0 } else { wide(Style::Message, how, scale) + px(12.) };
            if path.is_empty() {
                parts.push((Part::Words("As it is installed".to_owned(), Ink::Secondary, Style::Quiet), Rect { width: room, ..row }));
            } else if room - how_w >= px(90.) {
                // How it was installed at the right, beside Change….
                let path = the::fit_path(&path, Style::Mono, room - how_w, scale);
                let path_w = wide(Style::Mono, &path, scale).min(room - how_w);
                parts.push((Part::Words(path, Ink::Label, Style::Mono), Rect { width: path_w, ..row }));
                if self.is_saved(&Kept::Field(Control::Program)) {
                    let w = saved_wide(scale);
                    parts.push((Part::Saved(Kept::Field(Control::Program)), Rect { x: end - w, width: w, ..row }));
                } else if !how.is_empty() {
                    parts.push((Part::Words(how.to_owned(), Ink::Tertiary, Style::Message), Rect { x: end - (how_w - px(12.)), width: how_w - px(12.), ..row }));
                }
            } else {
                parts.push((Part::Words(the::fit_path(&path, Style::Mono, room, scale), Ink::Label, Style::Mono), Rect { width: room, ..row }));
            }
        }
        self.set_up_row(section, &profile.id, &mut parts, &mut y, (r, label_w, value_x, value_w), scale);
        // What it starts with.
        caption(&mut parts, &mut y, "Starts With".to_owned());
        let models = section.connection.models(profile.agent.name());
        let listed = models.as_deref().map(Vec::as_slice);
        let row = set(&mut parts, &mut y, "Model and effort");
        let model = self.on_its_way(Control::Model).map_or_else(|| model_label(listed, &profile.model), str::to_owned);
        let select_w = |words: &str| crate::app::look::select_wide(words, scale);
        let m = centred(row, select_w(&model).min(row.width), CONTROL);
        parts.push((Part::Select(Control::Model, model), m));
        let efforts = effort_offers(profile.agent, listed, &profile.model, &profile.effort);
        if efforts.len() > 1 || !profile.effort.is_empty() || self.on_its_way(Control::Effort).is_some() {
            let effort = self.on_its_way(Control::Effort).map_or_else(|| crate::models::effort_label(&profile.effort), str::to_owned);
            let e = Rect { x: m.x + m.width + px(6.), width: select_w(&effort).min((row.x + row.width - m.x - m.width - px(6.)).max(0)), ..m };
            parts.push((Part::Select(Control::Effort, effort), e));
        }
        for control in [Control::Model, Control::Effort] {
            if let Some(why) = self.refusal(control) {
                line(&mut parts, &mut y, value_x, section.said(why), Ink::Blocked);
            }
        }
        // What its chats and Terminals begin with, that it may do unasked.
        if let Some((access, ..)) = access_offers(profile.agent, &profile.arguments).into_iter().find(|(_, holds, _)| *holds) {
            let row = set(&mut parts, &mut y, MAY);
            let access = self.on_its_way(Control::Access).map_or(access, str::to_owned);
            let wide = select_w(&access).min(row.width);
            parts.push((Part::Select(Control::Access, access), centred(row, wide, CONTROL)));
            if let Some(why) = self.refusal(Control::Access) {
                line(&mut parts, &mut y, value_x, section.said(why), Ink::Blocked);
            }
        }
        let row = set(&mut parts, &mut y, "Arguments");
        // An example of the agent's own where it has one.
        let example = match profile.agent {
            Agent::Claude => "e.g. --chrome",
            Agent::Codex => "e.g. --search",
            _ => "",
        };
        let field = centred(row, row.width, CONTROL);
        parts.push((Part::Field(Control::Arguments, example.into()), field));
        if self.is_saved(&Kept::Field(Control::Arguments)) && self.refusal(Control::Arguments).is_none() {
            let w = saved_wide(scale);
            parts.push((Part::Saved(Kept::Field(Control::Arguments)), Rect { x: field.x + field.width - w - px(10.), width: w, ..field }));
        }
        if let Some(why) = self.refusal(Control::Arguments).or(self.refusal(Control::Remove)) {
            line(&mut parts, &mut y, value_x, section.said(why), Ink::Blocked);
        }
        // Which servers of its computer's list its agent is given, and the
        // way to that list, which every agent there shares.
        if let Some((_, given)) = section.servers.iter().find(|(agent, _)| agent == profile.agent.name()) {
            let row = set(&mut parts, &mut y, "MCP servers");
            let w = button_w("Edit…");
            let room = (row.width - w - px(10.)).max(0);
            let fits = |words: &str| wide(Style::Quiet, words, scale) <= room;
            let (words, ink, under) = match given {
                Given::No(why) if fits(why) => (why.clone(), Ink::Secondary, None),
                Given::No(why) => ("None".to_owned(), Ink::Secondary, Some(why.clone())),
                Given::Servers(names) if names.is_empty() => ("None".to_owned(), Ink::Secondary, None),
                Given::Servers(names) => (servers_in(names, fits), Ink::Label, None),
            };
            parts.push((Part::Words(words, ink, Style::Quiet), Rect { width: room, ..row }));
            parts.push((Part::Button(Spot::Servers, "Edit…".to_owned(), Look::Plain), Rect { x: row.x + row.width - w, ..centred(row, w, CONTROL) }));
            if let Some(why) = under {
                line(&mut parts, &mut y, value_x, why, Ink::Tertiary);
            }
        }
        // Its variables, a row each with its name and its value. Where its
        // computer cannot change one alone, their names.
        if section.setup || !profile.environment.is_empty() {
            y += px(10.);
            self.env_rows(&mut parts, &mut y, r.x, label_w, value_x, value_w, section.setup, scale);
            if let Some(why) = self.refusal(Control::Variable) {
                line(&mut parts, &mut y, value_x, section.said(why), Ink::Blocked);
            }
        }
        // Its colour, and whether pickers offer it, after what it starts
        // with: on a computer that keeps them, 0.29 or later, which says it
        // with its fallbacks.
        if section.carries {
            self.carry_parts(section, &profile, &mut parts, &mut y, (r, label_w, value_x, value_w), scale);
        }
        if !section.problems.is_empty() {
            y += px(10.);
            for problem in &section.problems {
                line(&mut parts, &mut y, r.x, problem.clone(), Ink::Blocked);
            }
        }
        (parts, y - r.y, head)
    }

    /// What carries a profile on, after what it starts with: its colour, whether
    /// pickers offer it, and, under their own caption, what starts in its
    /// place while its plan is used up. Each with a line on what it does,
    /// which a refusal of it takes.
    #[allow(clippy::too_many_arguments)]
    fn carry_parts(&self, section: &Section, profile: &Profile, parts: &mut Vec<(Part, Rect)>, y: &mut i32, (r, label_w, value_x, value_w): (Rect, i32, i32, i32), scale: f64) {
        let px = |n: f64| (n * scale).round() as i32;
        let row = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, label: &str| -> Rect { set_row(parts, y, label, (r, label_w, value_x, value_w), scale) };
        let note = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, words: String, refused: Option<&str>| {
            let (words, ink) = match refused {
                Some(why) => (section.said(why), Ink::Blocked),
                None => (words, Ink::Tertiary),
            };
            for line in lines_of(&words, Style::Note, value_w, 5, scale) {
                parts.push((Part::Words(line, ink, Style::Note), Rect { x: value_x, y: *y - px(3.), width: value_w, height: px(16.) }));
                *y += px(16.);
            }
        };
        let caption = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, words: &str| {
            *y += px(16.);
            parts.push((Part::Caption(words.to_owned()), Rect { x: r.x, y: *y, width: r.width, height: px(14.) }));
            *y += px(14. + 4.);
        };
        // Its colour: none, then each, as round marks, the one it has ringed.
        caption(parts, y, "Where It Is Named");
        let at = row(parts, y, "Colour");
        let has = match self.on_its_way(Control::Colour) {
            Some(colour) => new_tab::hue_of(colour),
            None => profile.colour,
        };
        let side = px(24.);
        let mut x = at.x;
        for hue in std::iter::once(None).chain((0..crate::profiles::COLOURS.len()).map(Some)) {
            if x + side > at.x + at.width {
                break;
            }
            parts.push((Part::Swatch(hue, hue == has), Rect { x, y: at.y + (at.height - side) / 2, width: side, height: side }));
            x += side + px(6.);
        }
        note(parts, y, "Marks it wherever it is named: in pickers, on tabs and in the list.".to_owned(), self.refusal(Control::Colour));
        // Whether pickers offer it.
        let at = row(parts, y, "In pickers");
        let switch = Rect { x: at.x, y: at.y + (at.height - px(the_scale::SWITCH.1)) / 2, width: px(the_scale::SWITCH.0), height: px(the_scale::SWITCH.1) };
        parts.push((Part::Switch(Spot::Pickers, self.shown_in_pickers()), switch));
        let words_x = switch.x + switch.width + px(10.);
        parts.push((Part::Words("Show in Pickers".to_owned(), Ink::Label, Style::Quiet), Rect { x: words_x, width: (at.x + at.width - words_x).max(0), ..at }));
        note(parts, y, "Off, no picker offers it. It stays here and signed in, and its conversations still resume.".to_owned(), self.refusal(Control::Shown));
        // What starts in its place while its plan is used up.
        caption(parts, y, "When Its Plan Is Used Up");
        let at = row(parts, y, "Start");
        let fallback = match self.on_its_way(Control::Fallback) {
            Some(shown) => shown.to_owned(),
            None => section.profile(&profile.fallback).map_or_else(|| if profile.fallback.is_empty() { "None".to_owned() } else { profile.fallback.clone() }, |to| to.title.clone()),
        };
        let w = crate::app::look::select_wide(&fallback, scale).max(px(120.)).min(at.width);
        parts.push((Part::Select(Control::Fallback, fallback), Rect { x: at.x, y: at.y + (at.height - px(CONTROL)) / 2, width: w, height: px(CONTROL) }));
        let says = if profile.fallback.is_empty() {
            "A start of it starts it, its plan used up or not. Choose a profile to start in its place, which the start then says.".to_owned()
        } else {
            format!("A start of {} starts that one in its place while its plan is used up, and says so.", profile.called())
        };
        note(parts, y, says, self.refusal(Control::Fallback));
    }

    /// Keeps a key typed into a field while a change of its profile is on
    /// its way: the field takes it once that is answered.
    fn keep_typed(&mut self, control: Control, key: Typing) {
        let Some(id) = self.chosen_id().map(str::to_owned) else { return };
        if self.adding.is_some() {
            return;
        }
        let row = Self::env_field(control).and_then(|(at, _)| self.env.get(at)).map(|row| row.held.clone().unwrap_or_else(|| row.name.value.trim().to_owned()));
        let same = self.typed.as_ref().is_some_and(|typed| typed.section == self.tab && typed.id == id && typed.control == control && typed.row == row);
        if !same {
            self.typed = Some(Typed { section: self.tab, id, control, row, keys: Vec::new() });
        }
        if let Some(typed) = &mut self.typed {
            typed.keys.push(key);
        }
    }

    /// The keys kept for a field, once no change of its profile is on its
    /// way: in the field they were typed into, found by its row's name
    /// where the rows moved; kept, as leaving it keeps it, where the
    /// person went on to another.
    pub fn take_typed(&mut self, view: View) {
        let Some(typed) = &self.typed else { return };
        if self.busy(&typed.id) {
            return;
        }
        let Some(typed) = self.typed.take() else { return };
        if typed.section != self.tab || self.chosen_id() != Some(typed.id.as_str()) || self.adding.is_some() {
            return;
        }
        let control = match (Self::env_field(typed.control), &typed.row) {
            (Some((_, half)), Some(name)) => {
                let Some(at) = self.env.iter().position(|row| row.held.as_deref() == Some(name.as_str())).or_else(|| self.env.iter().position(|row| row.held.is_none() && row.name.value.trim() == name)) else { return };
                let at = environment::field_at(at);
                match half {
                    Half::Name => Control::EnvName(at),
                    Half::Value => Control::EnvValue(at),
                }
            }
            _ => typed.control,
        };
        let focused = self.focus == Some(Spot::Field(typed.control));
        let Some(field) = self.field(control) else { return };
        let mut refused = None;
        for key in &typed.keys {
            match key {
                Typing::Key(key) => _ = field.edit_key(view, key),
                Typing::Text(words, true) if matches!(control, Control::EnvValue(_)) => refused = field.paste_value(words).err(),
                Typing::Text(words, pasted) => _ = field.insert(words, *pasted),
            }
        }
        self.forget_refusal(control);
        self.refuse_value(control, refused);
        self.grow_env(control);
        if focused {
            self.focus = Some(Spot::Field(control));
        } else if self.focus != Some(Spot::Field(control)) {
            self.keep(control, &view.waker());
        }
    }

    /// Whether keys typed into `control` wait for its profile's change.
    fn typed_for(&self, control: Control) -> bool {
        self.typed.as_ref().is_some_and(|typed| typed.control == control && !typed.keys.is_empty())
    }

    /// Whether the chosen profile shows in pickers, or will once its
    /// change is kept.
    fn shown_in_pickers(&self) -> bool {
        match self.on_its_way(Control::Shown) {
            Some(shown) => shown == "on",
            None => !self.chosen_id().and_then(|id| self.section()?.profile(id)).is_some_and(|profile| profile.hidden),
        }
    }

    /// Puts `text` on the pasteboard, which the button of `spot` says for a
    /// moment.
    fn copy(&mut self, view: View, spot: Spot, text: &str, waker: &Waker) {
        if !text.is_empty() && view.set_pasteboard_text(text).is_ok() {
            self.copied = Some((spot, Instant::now()));
            waker.wake_after(COPIED_FOR + Duration::from_millis(5));
        }
    }

    /// Whether the Copy Command of `spot` was pressed a moment ago.
    fn was_copied(&self, spot: &Spot) -> bool {
        self.copied.as_ref().is_some_and(|(copied, at)| copied == spot && at.elapsed() < COPIED_FOR)
    }

    /// Whether `spot` is the Update or "Update N Agents" that was pressed
    /// and waits.
    fn waits(&self, spot: &Spot) -> bool {
        if let Spot::Install(agent) = spot
            && self.installs(*agent)
        {
            return true;
        }
        self.pressing.as_ref().is_some_and(|pressing| pressing.spot == *spot) || self.starts.as_ref().is_some_and(|(pressed, _)| pressed == spot)
    }

    /// The controls Tab goes through, in the detail's order.
    fn controls(&self, layout: &Layout) -> Vec<Spot> {
        // A variable's eye and × are pressed, not gone through: Tab goes
        // from a name to its value and to the next row's name.
        let mut controls: Vec<Spot> = layout.top.iter().chain(&layout.parts).chain(&layout.foot).filter_map(|(part, _)| part.spot()).filter(|spot| !matches!(spot, Spot::Eye(_) | Spot::Unset(_))).collect();
        controls.dedup();
        // What stands over the list comes first, as it is read first.
        let over = layout.going.buttons.iter().map(|(spot, ..)| spot.clone()).chain(layout.going.away.map(|_| Spot::Away));
        let printed = layout.printed.iter().flat_map(|_| [Spot::Printed, Spot::PrintedCopy, Spot::PrintedClose]);
        controls.splice(0..0, over.chain(printed));
        // What stands over a profile's name comes after all under it: how
        // every limit is said, then its head's Duplicate… and Remove…, the
        // very last. Tab from the list reaches its name first, and Shift-Tab
        // from the name goes round to Remove….
        let last = |spot: &Spot| match spot {
            Spot::Shows(_) => 1,
            Spot::Duplicate(_) => 2,
            Spot::Remove(_) => 3,
            _ => 0,
        };
        controls.sort_by_key(last);
        // The line under the list after all of a profile's.
        controls.extend(layout.elsewhere.iter().flat_map(Laid::spots).map(|(spot, _)| spot));
        controls.extend(layout.lacking.iter().filter_map(Lacking::spot).map(|(spot, _)| spot));
        controls
    }

    /// Leaves the field that holds the keys: what was typed is kept.
    pub(super) fn blur(&mut self, waker: &Waker) {
        if let Some(Spot::Field(control)) = self.focus {
            self.focus = None;
            // Every field is kept when it is left, as Return keeps it; the
            // form's are kept until it is added. A row typed whose value is
            // still empty waits for it: its name alone is set by Return.
            let waits = Self::env_field(control).is_some_and(|(at, half)| half == Half::Value && self.env.get(at).is_some_and(|row| row.held.is_none() && row.value.value.is_empty()));
            if !waits {
                self.keep(control, waker);
            }
        }
    }

    /// Whether `spot` would change the chosen account while a change of
    /// it is on its way: it takes none until that is answered, and says
    /// nothing of it.
    fn held(&self, spot: &Spot) -> bool {
        // The form's, while what it says is on its way.
        if self.adding.is_some() {
            return self.adding_sent()
                && matches!(
                    spot,
                    Spot::Field(Control::Add | Control::NewProgram | Control::NewArguments | Control::NewHome | Control::EnvName(_) | Control::EnvValue(_))
                        | Spot::Select(Control::NewModel | Control::NewEffort | Control::NewAccess)
                        | Spot::FormAgent(_)
                        | Spot::FormSignIn(_)
                        | Spot::ChooseFolder
                        | Spot::ChooseProgram
                        | Spot::AddSave
                        | Spot::Eye(_)
                        | Spot::Unset(_)
                        | Spot::KeyRemove(_)
                        | Spot::KeyKeep(_)
                );
        }
        matches!(
            spot,
            Spot::Select(Control::Model | Control::Effort | Control::Access)
                | Spot::OwnLogin(_)
                | Spot::SharedLogin(_)
                | Spot::Remove(_)
                | Spot::ChangeProgram
                | Spot::ChooseProgram
                | Spot::Unset(_)
                | Spot::KeyRemove(_)
                | Spot::Field(Control::Name | Control::Arguments | Control::Program | Control::EnvName(_) | Control::EnvValue(_))
                | Spot::Select(Control::Fallback)
                | Spot::Colour(_)
                | Spot::Pickers
        )
            && self.chosen_id().is_some_and(|id| self.busy(id))
    }

    /// What a press on `spot` does, or Return on it.
    fn press(&mut self, view: View, spot: Spot, layout: &Layout, waker: &Waker) -> Outcome {
        let section = self.tab;
        if !matches!(spot, Spot::Field(_)) {
            self.blur(waker);
        }
        if self.held(&spot) {
            return Outcome::Stay;
        }
        match spot {
            Spot::Tab(at) => {
                self.close_output();
                self.choose_tab(at);
            }
            Spot::Refresh => return Outcome::Refresh,
            Spot::UpdateAll => self.update_all(waker),
            Spot::UpdateWhere => return Outcome::Where(layout.rect(self, &Spot::UpdateWhere).unwrap_or_default()),
            Spot::Going(Deed::Command, at, id) => {
                let command = self.command_of(at, id);
                self.copy(view, spot, &command, waker);
            }
            Spot::Going(deed, at, id) => return self.press_going(deed, at, id, waker),
            Spot::Moonship(names) => return Outcome::Moonship(names),
            Spot::Away => self.press_away(waker),
            Spot::Printed => self.focus = Some(Spot::Printed),
            Spot::PrintedClose => self.close_output(),
            Spot::Elsewhere(at) => return self.press_elsewhere(at, layout, waker),
            Spot::Set(set) => return Outcome::SetUp(set),
            Spot::PrintedCopy => {
                let printed = self.output.as_ref().map(|output| output.said.field.value.clone()).unwrap_or_default();
                self.copy(view, spot, &printed, waker);
            }
            Spot::Row(pick) => {
                self.leave_form();
                self.choose(pick);
            }
            Spot::RowSignIn(id) | Spot::SignIn(id) => {
                if let Some(profile) = self.section().and_then(|s| s.profile(&id)).cloned() {
                    return Outcome::SignIn(section, Box::new(profile));
                }
            }
            Spot::Add => {
                self.begin_add();
                self.detail_top = 0.;
            }
            Spot::More => return Outcome::More(layout.rect(self, &Spot::More).unwrap_or_default()),
            Spot::Update(ref id) => {
                let ids = vec![id.clone()];
                if self.section().is_some_and(|section| section.keeps) {
                    self.begin(spot, vec![(section, ids)], waker);
                } else {
                    self.press_update(spot, ids, waker);
                }
            }
            Spot::Install(agent) if self.installs(agent) => {}
            Spot::Install(agent) if self.section().is_some_and(|section| section.keeps) => self.begin_install(section, agent, waker),
            Spot::Install(agent) => return Outcome::Install(agent),
            Spot::CopyLine(agent) => {
                let line = crate::app::welcome::catalogue::entry(agent).map(|entry| entry.line()).unwrap_or_default();
                self.copy(view, spot, &line, waker);
            }
            Spot::Copy(ref id) => {
                let command = self.section().and_then(|s| s.connection.version(id)).map(|told| told.command).unwrap_or_default();
                self.copy(view, spot, &command, waker);
            }
            Spot::OwnLogin(id) => self.own_login(&id, true, waker),
            Spot::SharedLogin(id) => self.own_login(&id, false, waker),
            Spot::Field(control) => self.focus = Some(Spot::Field(control)),
            Spot::Select(Control::Model | Control::NewModel) => return Outcome::Models(layout.rect(self, &spot).unwrap_or_default()),
            Spot::Select(Control::Access | Control::NewAccess) => return Outcome::Accesses(layout.rect(self, &spot).unwrap_or_default()),
            Spot::Select(Control::Fallback) => return Outcome::Fallback(layout.rect(self, &spot).unwrap_or_default()),
            Spot::Colour(hue) => {
                let colour = hue.and_then(|hue| crate::profiles::COLOURS.get(hue)).copied().unwrap_or_default().to_owned();
                if let Some(id) = self.chosen_id().map(str::to_owned) {
                    self.change(self.tab, &id, super::Change::Colour(colour), waker);
                }
            }
            Spot::Pickers => {
                if let Some(id) = self.chosen_id().map(str::to_owned) {
                    let shown = self.shown_in_pickers();
                    self.change(self.tab, &id, super::Change::Shown(!shown), waker);
                }
            }
            Spot::Shows(used) => {
                if used != self.used {
                    return Outcome::Shows(used);
                }
            }
            Spot::Select(_) => return Outcome::Efforts(layout.rect(self, &spot).unwrap_or_default()),
            Spot::FormAgent(agent) => self.choose_agent(agent),
            Spot::FormSignIn(who) => {
                self.choose_sign_in(&who);
                if who == FOLDER {
                    self.focus = Some(Spot::Field(Control::NewHome));
                }
            }
            Spot::ChooseFolder => {
                self.asked_folder = true;
                return Outcome::ChooseFolder;
            }
            Spot::Remove(id) => self.ask_remove(&id),
            Spot::RemoveYes => self.remove(waker),
            Spot::RemoveNo => self.cancel_remove(),
            Spot::AddSave => self.add(waker),
            Spot::AddCancel => self.cancel_add(),
            Spot::ChangeProgram => self.change_program(),
            Spot::Duplicate(id) => self.duplicate(&id),
            Spot::Servers => return Outcome::Servers,
            Spot::Eye(at) => self.press_eye(at, waker),
            Spot::Unset(at) => self.press_unset(at, waker),
            // Only the row the question stands under.
            Spot::KeyRemove(at) if self.env_removing == Some(at) => self.unset_now(at, waker),
            Spot::KeyRemove(_) => {}
            Spot::KeyKeep(_) => self.keep_key(),
            Spot::AddVariable => self.add_variable(),
            Spot::PasteEnv => self.env_paste = Some(Copied::Asked(view.ask_pasteboard(false))),
            Spot::PasteAdd => {
                if let Some(Copied::Found(found, left)) = self.env_paste.take() {
                    self.add_pasted(found, left, waker);
                }
            }
            Spot::PasteCancel => self.env_paste = None,
            Spot::ChooseProgram => {
                self.asked_program = true;
                return Outcome::ChooseProgram;
            }
        }
        Outcome::Stay
    }

    /// What the row's menu offers: its profile's name, and what its page
    /// has a button for, that removes it last.
    pub fn row_jobs(&self, size: (usize, usize), scale: f64) -> (String, Vec<(String, Spot)>) {
        let title = self.chosen_profile().map(|profile| profile.title.clone()).unwrap_or_default();
        let layout = self.lay_out(size, scale);
        let mut jobs: Vec<(String, Spot)> = layout
            .top
            .iter()
            .chain(&layout.parts)
            .filter_map(|(part, _)| match part {
                Part::Button(spot @ (Spot::SignIn(_) | Spot::Update(_) | Spot::Copy(_) | Spot::Duplicate(_) | Spot::Remove(_)), words, _) => Some((words.clone(), spot.clone())),
                _ => None,
            })
            .collect();
        if self.has_others() {
            jobs.push(("Use on Another Computer…".to_owned(), Spot::Elsewhere(At::Use)));
        }
        jobs.sort_by_key(|(_, spot)| match spot {
            Spot::Remove(_) => 2,
            Spot::Duplicate(_) => 1,
            _ => 0,
        });
        (title, jobs)
    }

    /// A choice of the row's menu: what its button on the page does, where
    /// the page still has it.
    pub fn row_chosen(&mut self, view: View, spot: Spot, size: (usize, usize), scale: f64) -> Outcome {
        if !self.row_jobs(size, scale).1.iter().any(|(_, has)| *has == spot) {
            return Outcome::Stay;
        }
        let layout = self.lay_out(size, scale);
        self.press(view, spot, &layout, &view.waker())
    }

    /// What has no room in the head, for its "…": the words of each and
    /// the word `head_chosen` takes.
    pub fn folded_head(&self, size: (usize, usize), scale: f64) -> Vec<(String, &'static str)> {
        let layout = self.lay_out(size, scale);
        let words = HeadWords::of(self, layout.page_head.rect, scale);
        let (buttons, _) = words.buttons();
        layout
            .page_head
            .folded
            .iter()
            .filter_map(|&part| match layout.head_spot(part)? {
                Spot::Refresh => Some(("Check Again".to_owned(), "refresh")),
                Spot::Add => Some(("New Profile…".to_owned(), "add")),
                Spot::UpdateAll => Some((buttons.last().map(|button| button.words.to_owned()).unwrap_or_default(), "update-all")),
                _ => None,
            })
            .collect()
    }

    /// What the head's "…" holds of the profiles file: whether there is one.
    pub fn has_file(&self) -> bool {
        self.section().is_some_and(|section| !section.file.is_empty())
    }

    /// A choice of the head's "…" that its row had no room for.
    pub fn head_chosen(&mut self, word: &str, waker: &Waker) -> Outcome {
        match word {
            "refresh" => return Outcome::Refresh,
            "add" => {
                self.begin_add();
                self.detail_top = 0.;
            }
            "update-all" => self.update_all(waker),
            "take-away" => return Outcome::SetUp(Set::Away),
            word => return self.elsewhere_chosen(word, waker),
        }
        Outcome::Stay
    }

    /// Update N Agents: of every computer that keeps its updates; the tab's
    /// own, in a Terminal, where that is an earlier one.
    pub fn update_all(&mut self, waker: &Waker) {
        if self.earlier_updates() {
            let ids = self.section().map(Section::updatable).unwrap_or_default();
            self.press_update(Spot::UpdateAll, ids, waker);
        } else {
            let which = self.behind();
            // What it leaves out is named with what it does.
            self.names_left = !which.is_empty();
            self.begin(Spot::UpdateAll, which, waker);
        }
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        self.stand_still(size, scale);
        let outcome = self.take(view, event, size, scale);
        // What a key or a press put the focus on, or opened, is scrolled
        // into the detail's view.
        if matches!(event, Event::Key(_)) || matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Down) {
            self.show_focus(size, scale);
        }
        self.note_place(&self.lay_out(size, scale), scale);
        outcome
    }

    /// Keeps what is in sight of the detail where it is as something above
    /// it grows: what the plan has left and the version come a moment after
    /// the page opens, and a press would meet another control than the one
    /// it was meant for. At the detail's top they come in sight, as ever, but
    /// while the pointer or the keys are at a control under them: that stays
    /// where it is also where the detail's end leaves room under it.
    pub fn stand_still(&mut self, size: (usize, usize), scale: f64) {
        let layout = self.lay_out(size, scale);
        if let Some(stands) = self.stands.as_ref().filter(|stands| (self.detail_top > 0. || stands.held) && stands.of == (self.chosen.clone(), self.adding.is_some()))
            && let Some(y) = layout.parts.iter().find(|(part, _)| part.spot().as_ref() == Some(&stands.spot)).map(|(_, r)| r.y)
        {
            let by = f64::from(y - layout.detail_view.y) / scale - stands.y;
            if by.abs() * scale >= 1. {
                let most = if stands.held { f64::INFINITY } else { layout.detail_room() };
                self.detail_top = crate::between(self.detail_top + by, 0., most);
                return self.note_place(&self.lay_out(size, scale), scale);
            }
        }
        self.note_place(&layout, scale);
    }

    /// Notes what is to stay where it is: the control under the pointer,
    /// else the one with the keys, else the first in sight.
    fn note_place(&mut self, layout: &Layout, scale: f64) {
        let view = layout.detail_view;
        let seen = |r: &Rect| r.y >= view.y && r.y < view.y + view.height;
        let controls = || layout.parts.iter().filter(|(_, r)| seen(r)).filter_map(|(part, r)| Some((part.spot()?, r.y)));
        let at = |wanted: &Option<Spot>| controls().find(|(spot, _)| Some(spot) == wanted.as_ref());
        let person = at(&self.hover).or_else(|| at(&self.focus));
        let held = person.is_some();
        self.stands = person.or_else(|| controls().next()).map(|(spot, y)| Stands {
            of: (self.chosen.clone(), self.adding.is_some()),
            spot,
            y: f64::from(y - view.y) / scale,
            held,
        });
    }

    /// Scrolls the detail so that the part with the focus is in its view,
    /// with what is said under it.
    fn show_focus(&mut self, size: (usize, usize), scale: f64) {
        let Some(spot) = self.focus.clone() else { return };
        let layout = self.lay_out(size, scale);
        if let Some(laid) = &layout.elsewhere {
            return self.show_on_card(&spot, laid, scale);
        }
        if layout.foot.iter().chain(&layout.top).any(|(part, _)| part.spot().as_ref() == Some(&spot)) {
            return;
        }
        let Some(at) = layout.parts.iter().position(|(part, _)| part.spot().as_ref() == Some(&spot)) else { return };
        let r = layout.parts[at].1;
        // A refusal or a note right under it goes with it.
        let below = layout.parts[at + 1..].iter().take(3).filter(|(part, _)| matches!(part, Part::Words(..))).map(|(_, r)| r.y + r.height).filter(|end| *end - (r.y + r.height) < (48. * scale) as i32).max();
        let (top, bottom) = (r.y, below.unwrap_or(r.y + r.height).max(r.y + r.height));
        let view = layout.detail_view;
        let pad = (8. * scale).round() as i32;
        let by = if bottom + pad > view.y + view.height {
            f64::from(bottom + pad - (view.y + view.height)) / scale
        } else if top - pad < view.y {
            -f64::from(view.y - (top - pad)) / scale
        } else {
            return;
        };
        self.detail_top = crate::between(self.detail_top + by, 0., layout.detail_room());
    }

    /// Under the row of a variable, why its value did not take what was
    /// pasted into it.
    fn refuse_value(&mut self, control: Control, why: Option<&str>) {
        if let Some(why) = why
            && let Some((at, _)) = Self::env_field(control)
            && let Some(row) = self.env.get_mut(at)
        {
            row.refused = Some(why.to_owned());
        }
    }

    /// Something was typed in a field: what was said of it is over, and Esc
    /// asks anew before a form with words in it goes.
    fn was_typed(&mut self, control: Control) {
        self.forget_refusal(control);
        self.grow_env(control);
        if let Some(adding) = &mut self.adding {
            adding.asked = false;
        }
    }

    fn take(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let waker = view.waker();
        let layout = self.lay_out(size, scale);
        let field = match self.focus {
            Some(Spot::Field(control)) => Some(control),
            _ => None,
        };
        match &*text_keys::made(event) {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                match (key.code, held) {
                    // Esc: a field first, then a question or the form, then
                    // the page.
                    // Esc in the form: the variable being given a value
                    // first; then, where something was typed, a question
                    // once; then the form.
                    (0x35, _) if self.adding.is_some() => {
                        if let Some(control @ (Control::EnvName(_) | Control::EnvValue(_))) = field {
                            self.restore(control);
                        } else if self.env_removing.is_some() {
                            self.keep_key();
                        } else if let Some(adding) = self.adding.as_mut().filter(|adding| adding.typed() && !adding.asked) {
                            adding.asked = true;
                        } else {
                            self.cancel_add();
                        }
                    }
                    (0x35, _) => match field {
                        Some(Control::Add) => self.cancel_add(),
                        Some(control) => {
                            self.restore(control);
                            self.focus = None;
                        }
                        None if self.removing.is_some() => self.cancel_remove(),
                        None if self.env_removing.is_some() => self.keep_key(),
                        None if self.adding.is_some() => self.cancel_add(),
                        None if self.is_elsewhere() => self.leave_elsewhere(),
                        None if self.output.is_some() => self.close_output(),
                        None => return Outcome::Close,
                    },
                    // What a program printed is read, not written.
                    _ if self.focus == Some(Spot::Printed) && going::reads(key) => {
                        if let (Some(output), Some(printed)) = (&mut self.output, &layout.printed) {
                            output.said.key(view, key, printed.words, scale);
                        }
                    }
                    (0x30, 0 | modifiers::SHIFT) => {
                        let controls = self.controls(&layout);
                        if !controls.is_empty() {
                            let at = self.focus.as_ref().and_then(|focus| controls.iter().position(|spot| spot == focus));
                            let next = match (at, held == modifiers::SHIFT) {
                                (None, false) => 0,
                                (None, true) => controls.len() - 1,
                                (Some(at), false) => (at + 1) % controls.len(),
                                (Some(at), true) => (at + controls.len() - 1) % controls.len(),
                            };
                            self.blur(&waker);
                            self.focus = Some(controls[next].clone());
                            if let Some(Spot::Field(control)) = self.focus
                                && let Some(field) = self.field(control)
                            {
                                field.select_all();
                            }
                        }
                    }
                    // In that form ⌘Return adds (Ctrl+Return on Linux, as
                    // every other form of the App sends or saves with it);
                    // Return goes on to the next field, and adds from the last.
                    // The row being typed is kept first, as a press on the
                    // button keeps it; refused, nothing is added.
                    (0x24 | 0x4c, held) if held == if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND } && self.adding.is_some() => {
                        let kept = match field.and_then(Self::env_field) {
                            Some((at, _)) => {
                                let typed = self.env.get(at).is_some_and(|row| row.held.is_none());
                                let control = if typed { Control::EnvValue(environment::field_at(at)) } else { field.unwrap_or(Control::Add) };
                                self.focus = None;
                                let kept = self.keep(control, &waker);
                                if !kept {
                                    self.focus = Some(Spot::Field(control));
                                }
                                kept
                            }
                            None => {
                                self.blur(&waker);
                                true
                            }
                        };
                        if kept {
                            self.add(&waker);
                        }
                    }
                    (0x24 | 0x4c, 0) if self.adding.is_some() && self.section().is_some_and(|section| section.setup) && matches!(field, Some(Control::Add | Control::NewHome | Control::NewProgram | Control::NewArguments)) => match field {
                        Some(Control::Add) if self.adding.as_ref().is_some_and(|adding| adding.folder && has_login(adding.agent)) => self.focus = Some(Spot::Field(Control::NewHome)),
                        Some(Control::Add | Control::NewHome) => self.focus = Some(Spot::Field(Control::NewProgram)),
                        Some(Control::NewProgram) => self.focus = Some(Spot::Field(Control::NewArguments)),
                        _ => self.add(&waker),
                    },
                    // In a row: from a name to its value; a value is set, and
                    // the keys go to the empty row's name.
                    (0x24 | 0x4c, 0) if matches!(field, Some(Control::EnvName(_) | Control::EnvValue(_))) => match field {
                        Some(Control::EnvName(at)) => {
                            if self.keep(Control::EnvName(at), &waker) {
                                self.focus = Some(Spot::Field(Control::EnvValue(at)));
                            }
                        }
                        Some(control) if self.keep(control, &waker) => {
                            self.refill_env();
                            self.focus = Some(Spot::Field(Control::EnvName(environment::field_at(self.empty_row()))));
                        }
                        _ => {}
                    },
                    (0x24 | 0x4c, 0) => match (field, self.focus.clone()) {
                        (Some(Control::Add), _) => self.add(&waker),
                        (Some(control), _) => {
                            self.keep(control, &waker);
                        }
                        (None, Some(spot)) => return self.press(view, spot, &layout, &waker),
                        (None, None) if self.is_elsewhere() => return self.elsewhere_main(&layout, &waker),
                        (None, None) => {}
                    },
                    // Space ticks, as everywhere.
                    (0x31, 0) if matches!(self.focus, Some(Spot::Elsewhere(_))) => {
                        if let Some(spot) = self.focus.clone() {
                            return self.press(view, spot, &layout, &waker);
                        }
                    }
                    (0x7e | 0x7d, 0) if self.is_elsewhere() => {}
                    // Up and Down go between the ways to sign in.
                    (0x7e | 0x7d, 0) if matches!(self.focus, Some(Spot::FormSignIn(_))) => {
                        let ways: Vec<Spot> = layout.parts.iter().filter(|(part, _)| matches!(part, Part::Choice(..))).filter_map(|(part, _)| part.spot()).collect();
                        if let Some(at) = ways.iter().position(|way| self.focus.as_ref() == Some(way)) {
                            let to = if key.code == 0x7d { (at + 1).min(ways.len() - 1) } else { at.saturating_sub(1) };
                            self.focus = Some(ways[to].clone());
                        }
                    }
                    (0x31, 0) if matches!(self.focus, Some(Spot::FormSignIn(_))) => {
                        if let Some(spot) = self.focus.clone() {
                            return self.press(view, spot, &layout, &waker);
                        }
                    }
                    // In the form the arrows change nothing: only Esc puts
                    // it away, and asks first where something was typed.
                    (0x7e | 0x7d, 0) if field.is_none() && self.adding.is_some() => {}
                    (0x7e | 0x7d, 0) if field.is_none() => {
                        let rows = self.rows();
                        if !rows.is_empty() {
                            let at = self.chosen.as_ref().and_then(|chosen| rows.iter().position(|row| row == chosen));
                            let to = match (at, key.code == 0x7d) {
                                (None, _) => 0,
                                (Some(at), true) => (at + 1).min(rows.len() - 1),
                                (Some(at), false) => at.saturating_sub(1),
                            };
                            self.adding = None;
                            self.focus = None;
                            self.choose(rows[to].clone());
                            self.reveal(&layout, scale);
                        }
                    }
                    _ if field.is_some_and(|control| self.held(&Spot::Field(control))) => {
                        if let Some(control) = field {
                            self.keep_typed(control, Typing::Key(key.clone()));
                        }
                    }
                    _ => {
                        if let Some(control) = field
                            && let Some(text) = self.field(control)
                            && text.edit_key(view, key)
                        {
                            self.was_typed(control);
                        }
                    }
                }
            }
            Event::Text(words) | Event::Paste(words) if field.is_some_and(|control| self.held(&Spot::Field(control))) => {
                if let Some(control) = field {
                    self.keep_typed(control, Typing::Text(words.clone(), matches!(event, Event::Paste(_))));
                }
            }
            Event::Marked { .. } if field.is_some_and(|control| self.held(&Spot::Field(control))) => {}
            Event::Paste(words) if matches!(field, Some(Control::EnvName(_))) && {
                let at = field.and_then(Self::env_field).map_or(0, |(at, _)| at);
                self.paste_env(at, words, &waker)
            } => {}
            Event::Paste(words) if matches!(field, Some(Control::EnvValue(_))) => {
                let control = field.unwrap_or(Control::Name);
                match self.field(control).map(|text| text.paste_value(words)) {
                    Some(Ok(true)) => self.was_typed(control),
                    Some(Err(why)) => self.refuse_value(control, Some(why)),
                    Some(Ok(false)) | None => {}
                }
            }
            Event::Text(words) | Event::Paste(words) if field.is_some() => {
                let control = field.unwrap_or(Control::Name);
                if self.field(control).is_some_and(|text| text.insert(words, matches!(event, Event::Paste(_)))) {
                    self.was_typed(control);
                }
            }
            Event::Marked { text, selected } if field.is_some() => {
                if let Some(field) = field.and_then(|control| self.field(control)) {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
            }
            Event::Copy if self.focus == Some(Spot::Printed) => {
                if let Some(words) = self.output.as_ref().and_then(|output| output.said.field.selected_text()) {
                    let _ = view.set_pasteboard_text(words);
                }
            }
            Event::Copy => {
                if let Some(field) = field.and_then(|control| self.field(control))
                    && let Some(words) = field.selected_text()
                {
                    let _ = view.set_pasteboard_text(words);
                }
            }
            Event::Scroll(scroll) => {
                let (x, y) = (scroll.x, scroll.y);
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                if let Some(printed) = layout.printed.as_ref().filter(|printed| printed.words.contains(x, y)) {
                    if let Some(output) = &self.output {
                        output.said.scroll(scroll.dy, scroll.precise, printed.words, scale);
                    }
                } else if let Some(laid) = &layout.elsewhere {
                    self.scroll_elsewhere(by, laid, scale);
                } else if layout.going.view.contains(x, y) && layout.going.room(scale) > 0. {
                    (self.going_top, self.going_to) = (crate::between(layout.going.top - by, 0., layout.going.room(scale)), None);
                } else if layout.rows_view.contains(x, y) {
                    let room = f64::from((layout.rows_full - layout.rows_view.height).max(0)) / scale;
                    self.list_top = crate::between(self.list_top - by, 0., room);
                } else if layout.detail_view.contains(x, y) {
                    self.detail_top = crate::between(self.detail_top - by, 0., layout.detail_room());
                }
                self.hover = None;
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let spot = layout.at(self, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match &spot {
                            Some(Spot::Field(_) | Spot::Printed) => Pointer::Text,
                            Some(spot) if spot.pressable() => Pointer::Link,
                            _ => Pointer::Arrow,
                        });
                        if self.hover != spot {
                            let tip = spot.as_ref().and_then(|spot| self.row_tip(spot));
                            let had = self.hover.as_ref().and_then(|spot| self.row_tip(spot));
                            if tip.is_some() || had.is_some() {
                                view.tool_tip(tip.as_deref());
                            }
                        }
                        self.hover = spot;
                    }
                    MouseKind::Down if layout.page_head.unseen(mouse.x, mouse.y) => {}
                    // In Settings the rest is Settings'.
                    MouseKind::Down if !layout.sheet.contains(mouse.x, mouse.y) && self.inside.is_some() => return Outcome::Stay,
                    MouseKind::Down if !layout.sheet.contains(mouse.x, mouse.y) => {
                        self.blur(&waker);
                        return Outcome::Close;
                    }
                    MouseKind::Down if mouse.second() => {
                        if let Some(Spot::Row(Pick::Profile(id)) | Spot::RowSignIn(id)) = spot {
                            self.press(view, Spot::Row(Pick::Profile(id)), &layout, &waker);
                            self.cancel_remove();
                            return Outcome::Row;
                        }
                    }
                    // No other button of the pointer presses anything here.
                    MouseKind::Down if mouse.button != 0 => {}
                    MouseKind::Down => match spot {
                        Some(Spot::Field(control)) => {
                            // As it is drawn while it is pressed.
                            let words = layout.rect(self, &Spot::Field(control)).map(|r| self.words_in(control, r, &layout, scale));
                            if field != Some(control) {
                                self.blur(&waker);
                            }
                            if self.held(&Spot::Field(control)) {
                                return Outcome::Stay;
                            }
                            self.focus = Some(Spot::Field(control));
                            if let (Some(text), Some(words)) = (self.field(control), words) {
                                text.pointer_in(face(control), mouse, words, scale);
                            }
                        }
                        Some(Spot::Printed) => {
                            self.blur(&waker);
                            self.focus = Some(Spot::Printed);
                            if let (Some(output), Some(printed)) = (&mut self.output, &layout.printed) {
                                output.said.mouse(mouse, printed.words, scale);
                            }
                        }
                        Some(spot) => {
                            if !matches!(spot, Spot::Row(_) | Spot::Tab(_)) {
                                self.focus = self.focus.take().filter(|focus| *focus == spot || matches!(focus, Spot::Field(_)));
                            }
                            return self.press(view, spot, &layout, &waker);
                        }
                        None => {
                            self.blur(&waker);
                            self.focus = None;
                        }
                    },
                    MouseKind::Dragged | MouseKind::Up if self.focus == Some(Spot::Printed) => {
                        if let (Some(output), Some(printed)) = (&mut self.output, &layout.printed) {
                            output.said.mouse(mouse, printed.words, scale);
                        }
                    }
                    MouseKind::Dragged | MouseKind::Up => {
                        if let Some(control) = field
                            && let Some(r) = layout.rect(self, &Spot::Field(control))
                        {
                            let words = self.words_in(control, r, &layout, scale);
                            if let Some(text) = self.field(control) {
                                text.pointer_in(face(control), mouse, words, scale);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// Where the words of the field at `r` stand in it, as it is drawn:
    /// before its eye, before Saved, and before what says that Return saves
    /// a value.
    fn words_in(&self, control: Control, r: Rect, layout: &Layout, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        let mut words = Rect { x: r.x + px(10.), width: r.width - px(20.), ..r };
        let value = Self::env_field(control).and_then(|(at, half)| (half == Half::Value).then_some(at));
        if value.is_some_and(|at| self.eye(at).is_some()) {
            words.width -= px(26.);
        }
        // While Saved shows in it, what it holds ends 8 points before it,
        // cut with an ellipsis.
        if let Some(saved) = layout.parts.iter().find_map(|(part, at)| (matches!(part, Part::Saved(_)) && at.x > r.x && at.x < r.x + r.width && at.y < r.y + r.height && at.y + at.height > r.y).then_some(at.x)) {
            words.width = words.width.min(saved - px(8.) - words.x).max(0);
        }
        if self.focus == Some(Spot::Field(control)) && value.is_some_and(|at| self.typing_value(at)) {
            words.width -= wide(Style::Note, RETURN_SAVES, scale) + px(8.);
        }
        words
    }

    fn forget_refusal(&mut self, control: Control) {
        if self.refused.as_ref().is_some_and(|(.., at, _)| *at == control) {
            self.refused = None;
        }
        // A row's own, once what it says is changed.
        if let Some((at, _)) = Self::env_field(control)
            && let Some(row) = self.env.get_mut(at)
        {
            row.refused = None;
        }
    }

    /// Scrolls the list so that the chosen row is in view.
    fn reveal(&mut self, layout: &Layout, scale: f64) {
        let Some(at) = self.rows().iter().position(|row| Some(row) == self.chosen.as_ref()) else { return };
        let top = at as f64 * (ROW + ROW_GAP);
        let room = f64::from(layout.rows_view.height) / scale;
        if top < self.list_top {
            self.list_top = top;
        } else if top + ROW > self.list_top + room {
            self.list_top = top + ROW - room;
        }
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Rect {
        let layout = self.lay_out(size, scale);
        let c = &theme.chrome;
        // A page as Settings is.
        if self.inside.is_none() {
            crate::app::look::page(&mut Paint { marks: &mut *marks, scale }, size, layout.sheet, theme);
        }
        let mut p = Paint { marks, scale };
        let mut caret = Rect::default();
        let clock = (limits::now(), new_tab::offset());
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot) || self.waits(spot);
        let focused = |spot: &Spot| self.focus.as_ref() == Some(spot);
        // Its part of the head.
        {
            let words = HeadWords::of(self, layout.page_head.rect, scale);
            let (buttons, _) = words.buttons();
            let bits = words.bits();
            let of = |spot: &Option<Spot>| spot.as_ref().and_then(|spot| layout.head_part(spot));
            let pressed = [Spot::UpdateAll, Spot::UpdateWhere].into_iter().find(|spot| self.waits(spot)).and_then(|spot| layout.head_part(&spot));
            let lit = page::Lit { hover: of(&self.hover), pressed, keys: of(&self.focus) };
            page::head(&mut p, &layout.page_head, &words.head(&buttons, &bits), lit, theme, &mut |_, _, _| {});
        }
        // The computers as the window's segments.
        if let Some(r) = layout.tabs_box {
            let each: Vec<Rect> = layout.tabs.iter().map(|&(_, t)| t).collect();
            let titles: Vec<String> = layout.tabs.iter().map(|&(at, _)| self.sections.get(at).map(|s| visible(&s.titled(s.updatable().len()))).unwrap_or_default()).collect();
            let words: Vec<&str> = titles.iter().map(String::as_str).collect();
            let chosen = layout.tabs.iter().position(|&(at, _)| at == self.tab);
            let hover = layout.tabs.iter().position(|&(at, _)| lit(&Spot::Tab(at)));
            the::segmented(&mut p, r, &each, &words, chosen, hover, Face_::REST, theme);
        }
        let hair = p.px(1.).max(1);
        // Without a head the crumb's own line is there.
        if layout.head.height > 0 {
            p.fill(Rect { x: layout.sheet.x, y: layout.head.y + layout.head.height, width: layout.sheet.width, height: hair }, 0., theme.edge());
        }
        self.draw_going(&mut p, &layout, theme);
        if let Some(printed) = &layout.printed {
            self.draw_printed(&mut p, printed, theme);
            return caret;
        }
        if let Some(laid) = &layout.elsewhere {
            self.draw_elsewhere(&mut p, laid, theme);
            return caret;
        }
        let Some(section) = self.section() else { return caret };
        if let Some(r) = layout.earlier {
            p.text(r, &Agents::without_profiles(section), Style::Quiet, Align::Start, c.secondary);
            return caret;
        }
        p.fill(Rect { x: layout.list.x + layout.list.width, y: layout.body.y, width: hair, height: layout.body.height }, 0., theme.edge());
        for lacking in &layout.lacking {
            self.draw_lacking(&mut p, lacking, theme);
        }
        // The list.
        let edge = p.px(2.);
        let view = layout.rows_view;
        p.marks.push(Mark::Clip(Some(Rect { x: view.x, y: view.y - edge, width: view.width, height: view.height + 2 * edge })));
        // The profile the form makes, chosen in the chosen one's place.
        if let (Some(r), Some(adding)) = (layout.making, &self.adding) {
            p.fill(r, the_scale::HIGHLIGHT, theme.over());
            let tile = Rect { x: r.x + p.px(10.), y: r.y + (r.height - p.px(TILE)) / 2, width: p.px(TILE), height: p.px(TILE) };
            draw_tile(&mut p, tile, Some(adding.agent), false, theme);
            if !layout.tiles {
                let x = tile.x + tile.width + p.px(11.);
                let text = Rect { x, width: (r.x + r.width - p.px(14.) - x).max(0), ..r };
                let first = Rect { y: r.y + p.px(7.), height: p.px(18.), ..text };
                let title = adding.agent.title();
                let name = visible(adding.name.value.trim());
                if !name.is_empty() && layout.list.width < p.px(LIST) {
                    // In a list narrowed, its name alone, as the others'.
                    p.text(first, &name, Style::Quiet, Align::Start, c.label);
                } else {
                    p.text(first, title, Style::Quiet, Align::Start, c.label);
                    let title_w = wide(Style::Quiet, title, scale) + p.px(6.);
                    if !name.is_empty() && title_w < first.width {
                        p.text(Rect { x: first.x + title_w, width: first.width - title_w, ..first }, &name, Style::Quiet, Align::Start, c.secondary);
                    }
                }
                p.text(Rect { y: r.y + p.px(25.), height: p.px(17.), ..text }, "New profile", Style::Message, Align::Start, c.tertiary);
            }
        }
        for (pick, r) in &layout.rows {
            let spot = Spot::Row(pick.clone());
            if self.chosen.as_ref() == Some(pick) && layout.making.is_none() || lit(&spot) {
                p.fill(*r, the_scale::HIGHLIGHT, theme.over());
            }
            let tile = Rect { x: r.x + p.px(10.), y: r.y + (r.height - p.px(TILE)) / 2, width: p.px(TILE), height: p.px(TILE) };
            let (agent, profile) = match pick {
                Pick::Profile(id) => (section.profile(id).map(|profile| profile.agent), section.profile(id)),
                Pick::Missing(agent) => (Some(*agent), None),
            };
            draw_tile(&mut p, tile, agent, profile.is_none(), theme);
            if layout.tiles {
                if let Some(marked) = profile.and_then(|profile| section.marked(profile)) {
                    p.fill(Rect { x: tile.x + tile.width - p.px(4.), y: tile.y - p.px(2.), width: p.px(6.), height: p.px(6.) }, 3., tint(marked.ink(theme), 0xff));
                }
                continue;
            }
            // From the end back: Sign in…, or the ring and what is left,
            // and the dot of an update.
            let mut end = r.x + r.width - p.px(10.);
            if let Some(profile) = profile {
                if let Some(b) = layout.row_sign_in(self, &profile.id, *r) {
                    draw_button(&mut p, b, "Sign In…", Look::Plain, lit(&Spot::RowSignIn(profile.id.clone())), false, theme);
                    end = b.x - p.px(6.);
                } else if let Some((left, tone, words)) = self.row_left(section, &profile.id) {
                    // As every place says it; a plan used up in the waiting
                    // colour, which is no failure.
                    let tone = if tone == Tone::Error { Tone::Warning } else { tone };
                    let w = wide(Style::Figure, &words, scale);
                    let ink = if tone == Tone::Plain { c.secondary } else { new_tab::ink(tone, theme) };
                    p.text(Rect { x: end - w, width: w, ..*r }, &words, Style::Figure, Align::End, ink);
                    end -= w + p.px(6.);
                    let ring = Rect { x: end - p.px(14.), y: r.y + (r.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) };
                    marks::ring(&mut p, ring, left / 100., tone, theme);
                    end = ring.x - p.px(6.);
                } else if section.connection.asking_usage(&profile.id) {
                    let ring = Rect { x: end - p.px(14.), y: r.y + (r.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) };
                    // The track alone, while it is asked.
                    marks::ring(&mut p, ring, 0., Tone::Plain, theme);
                    end = ring.x - p.px(6.);
                }
                match section.marked(profile) {
                    None => {}
                    Some(Marked::Behind) => {
                        let dot = Rect { x: end - p.px(6.), y: r.y + (r.height - p.px(6.)) / 2, width: p.px(6.), height: p.px(6.) };
                        p.fill(dot, 3., tint(theme.accent(), 0xff));
                        end = dot.x - p.px(6.);
                    }
                    // How its update stands, in the dot's place.
                    Some(marked) => {
                        let sign = Rect { x: end - p.px(14.), width: p.px(14.), ..*r };
                        p.sized(sign, marked.icon(self.step.get()), 14., marked.ink(theme));
                        end = sign.x - p.px(6.);
                    }
                }
            }
            let x = tile.x + tile.width + p.px(11.);
            let text = Rect { x, width: (end - p.px(4.) - x).max(0), ..*r };
            let (name, account) = match profile {
                Some(profile) => (profile.agent.title(), profile.name.as_str()),
                None => (agent.map_or("", Agent::title), ""),
            };
            let first = Rect { y: r.y + p.px(7.), height: p.px(18.), ..text };
            let second = Rect { y: r.y + p.px(25.), height: p.px(17.), ..text };
            let dim = profile.is_none();
            let name_w = wide(Style::Quiet, name, scale);
            if account.is_empty() {
                p.text(first, name, Style::Quiet, Align::Start, if dim { c.tertiary } else { c.label });
            } else {
                // The account tells two of one agent apart, beside the
                // agent's name; where both do not fit, alone, as the tile
                // tells the agent.
                let account = visible(account);
                let gap = p.px(6.);
                let account_w = wide(Style::Quiet, &account, scale);
                // Its colour's mark before its own name.
                let hue = profile.and_then(|profile| profile.colour);
                let mark_w = if hue.is_some() { p.px(new_tab::MARK) } else { 0 };
                if name_w + gap + mark_w + account_w <= first.width {
                    p.text(first, name, Style::Quiet, Align::Start, if dim { c.tertiary } else { c.label });
                    let mut x = first.x + name_w + gap;
                    if let Some(hue) = hue {
                        x = new_tab::mark(&mut p, x, first, hue, theme);
                    }
                    p.text(Rect { x, width: (first.x + first.width - x).max(0), ..first }, &account, Style::Quiet, Align::Start, c.secondary);
                } else {
                    let mut x = first.x;
                    if let Some(hue) = hue {
                        x = new_tab::mark(&mut p, x, first, hue, theme);
                    }
                    p.text(Rect { x, width: (first.x + first.width - x).max(0), ..first }, &account, Style::Quiet, Align::Start, if dim { c.tertiary } else { c.label });
                }
            }
            let lines = self.second_lines(section, pick);
            let said = lines.iter().find(|said| wide(Style::Message, said, scale) <= second.width).or(lines.last()).cloned().unwrap_or_default();
            p.text(second, &said, Style::Message, Align::Start, c.tertiary);
        }
        p.marks.push(Mark::Clip(None));
        // The detail.
        let view = layout.detail_view;
        p.marks.push(Mark::Clip(Some(view)));
        let told = self.chosen_id().and_then(|id| self.reading(id));
        // The foot and a profile's head stay where they are, out of the
        // view's clip.
        let fixed = |r: &Rect| layout.foot.iter().chain(&layout.top).any(|(_, at)| at == r);
        for (part, r) in layout.parts.iter().chain(&layout.foot).chain(&layout.top) {
            if fixed(r) && !matches!(p.marks.last(), Some(Mark::Clip(None))) {
                p.marks.push(Mark::Clip(None));
            }
            match part {
                Part::Tile(agent, dim) => draw_tile(&mut p, *r, *agent, *dim, theme),
                Part::Name(name, account) => {
                    p.text(*r, name, Style::Dialog, Align::Start, c.label);
                    let w = wide(Style::Dialog, name, scale) + p.px(7.);
                    if !account.is_empty() && w < r.width {
                        p.text(Rect { x: r.x + w, width: r.width - w, ..*r }, &visible(account), Style::Task, Align::Start, c.secondary);
                    }
                }
                Part::Words(words, ink, style) => p.text(*r, &visible(words), *style, Align::Start, ink_of(*ink, theme)),
                Part::Version(words) => p.text(*r, words, Style::Entry, Align::Start, c.secondary),
                Part::State(words, ink) => p.text(*r, words, Style::Entry, Align::Start, ink_of(*ink, theme)),
                // A section's title, as Settings writes one, in the room
                // the caption had.
                Part::Caption(words) => p.text(Rect { y: r.y - p.px(3.), height: r.height + p.px(6.), ..*r }, words, Style::Headline, Align::Start, c.label),
                Part::Window(at) => {
                    if let Some(Told::Left(usage, _)) = &told
                        && let Some(window) = usage.windows.get(*at)
                    {
                        limits::draw(&mut p, *r, window, limits::PAGE, clock, self.used, theme);
                    }
                }
                Part::Label(words) => p.text(*r, words, Style::Quiet, Align::Start, c.secondary),
                // Held while a change of its account is on its way: quiet.
                Part::Button(spot, words, look) if self.held(spot) => {
                    let kind = if *look == Look::Plain { the::Kind::Plain } else { the::Kind::Quiet };
                    the::button(&mut p, *r, words, None, kind, Face_::REST.off(true), theme);
                }
                Part::Button(spot, words, look) => draw_button(&mut p, *r, words, *look, lit(spot), focused(spot), theme),
                Part::Field(control, hint) => {
                    let spot = Spot::Field(*control);
                    let has = focused(&spot);
                    let row = Agents::env_field(*control);
                    // A row's field refused is marked in the warning ink.
                    let refused = self.env_refused(*control);
                    the::field(&mut p, *r, Face_::REST.focused(has), theme);
                    if refused && !has {
                        the::edge_of(&mut p, *r, the_scale::CONTROL, 1.5, tint(ink_of(Ink::Blocked, theme), 0xff));
                    }
                    let inner = self.words_in(*control, *r, &layout, scale);
                    // A value, while it is typed in the detail, says quietly
                    // that Return saves it.
                    if let Some((at, Half::Value)) = row {
                        if has && self.typing_value(at) {
                            let w = wide(Style::Note, RETURN_SAVES, scale);
                            p.text(Rect { x: inner.x + inner.width + p.px(8.), width: w, ..inner }, RETURN_SAVES, Style::Note, Align::End, c.tertiary);
                        }
                        if self.dotted(at) {
                            p.text(inner, DOTS, Style::Mono, Align::Start, c.tertiary);
                            continue;
                        }
                    }
                    // A field clips its words to itself: one the detail
                    // scrolled partly out of its view is drawn as plain
                    // words, which end where the detail does.
                    let whole = fixed(r) || r.y >= view.y && r.y + r.height <= view.y + view.height;
                    match self.field_of(*control) {
                        Some(field) if !whole => {
                            let (words, ink) = if field.value.is_empty() { (hint.clone(), c.secondary) } else { (visible(&field.value), c.label) };
                            p.text(inner, &words, face(*control), Align::Start, ink);
                        }
                        Some(field) => {
                            if let Some(at) = field.paint_in(face(*control), &mut p, theme, inner, has, hint) {
                                caret = at;
                            }
                        }
                        None => {}
                    }
                    // A field ends its own clip: what follows it in the
                    // detail stays in the detail's view.
                    if !fixed(r) {
                        p.marks.push(Mark::Clip(Some(view)));
                    }
                    if self.on_its_way(*control).is_some() || (*control == Control::Add && self.adding_sent()) || self.typed_for(*control) {
                        p.sized(Rect { x: r.x + r.width - p.px(24.), width: p.px(16.), ..*r }, Icon::Spinner(0), 12., c.tertiary);
                    }
                }
                Part::Select(control, words) => {
                    let spot = part.spot().unwrap_or(Spot::Select(*control));
                    let quiet = self.on_its_way(*control).is_some() || self.held(&spot);
                    the::select(&mut p, *r, &visible(words), Face_::hover(lit(&spot)).focused(focused(&spot)).off(quiet), theme);
                }
                Part::Variable(name) => {
                    the::field(&mut p, *r, Face_::REST, theme);
                    let inner = Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..*r };
                    match name.is_empty() {
                        true => p.text(inner, DOTS, Style::Mono, Align::Start, c.tertiary),
                        false => p.text(inner, &visible(name), Style::Mono, Align::Start, c.label),
                    }
                }
                // A list's caption, as written.
                Part::Eye(at, open) => {
                    let spot = Spot::Eye(*at);
                    if (lit(&spot) || focused(&spot)) && !self.held(&spot) {
                        p.fill(*r, the_scale::CONTROL, theme.over());
                    }
                    let ink = if *open { theme.accent() } else if lit(&spot) { c.label } else { c.secondary };
                    p.sized(Rect { x: r.x + (r.width - p.px(15.)) / 2, width: p.px(15.), ..*r }, Icon::Eye, 15., ink);
                }
                Part::Cross(at) => {
                    let spot = Spot::Unset(*at);
                    if (lit(&spot) || focused(&spot)) && !self.held(&spot) {
                        p.fill(Rect { x: r.x + p.px(2.), y: r.y + (r.height - p.px(24.)) / 2, width: p.px(24.), height: p.px(24.) }, the_scale::CONTROL, theme.over());
                    }
                    let ink = if (lit(&spot) || focused(&spot)) && !self.held(&spot) { c.label } else { c.tertiary };
                    p.sized(Rect { x: r.x + (r.width - p.px(12.)) / 2, width: p.px(12.), ..*r }, Icon::Close, 11., ink);
                }
                Part::Asks(_) => p.text(*r, "Remove this key?", Style::Note, Align::End, c.secondary),
                Part::Saved(_) => p.saved(*r, theme),
                Part::AgentChip(agent, chosen) => {
                    let spot = Spot::FormAgent(*agent);
                    // As the window's segment: the chosen one lifted with
                    // its edge, the others lit on a hover.
                    if *chosen || lit(&spot) {
                        p.fill(*r, the_scale::CONTROL, theme.over());
                    }
                    if *chosen {
                        p.fill(*r, the_scale::CONTROL, theme.over());
                        the::edge(&mut p, *r, the_scale::CONTROL, theme.strong_edge());
                    } else {
                        the::edge(&mut p, *r, the_scale::CONTROL, theme.edge());
                    }
                    if focused(&spot) {
                        the::ring(&mut p, *r, the_scale::CONTROL, theme);
                    }
                    let side = p.px(18.);
                    let at = Rect { x: r.x + p.px(7.), y: r.y + (r.height - side) / 2, width: side, height: side };
                    draw_tile(&mut p, at, Some(*agent), false, theme);
                    let x = r.x + p.px(7. + 18. + 8.);
                    p.text(Rect { x, width: (r.x + r.width - x).max(0), ..*r }, agent.title(), Style::Entry, Align::Start, if *chosen || lit(&spot) { c.label } else { c.secondary });
                }
                Part::Choice(who, title, line, on) => {
                    let spot = Spot::FormSignIn(who.clone());
                    if *on || lit(&spot) {
                        p.fill(*r, the_scale::HIGHLIGHT, theme.over());
                    }
                    if focused(&spot) {
                        the::ring(&mut p, *r, the_scale::HIGHLIGHT, theme);
                    }
                    // Its round mark: the accent's, a dot in it, where chosen.
                    let mark = Rect { x: r.x + p.px(10.), y: r.y + p.px(10.), width: p.px(16.), height: p.px(16.) };
                    p.fill(mark, 8., tint(if *on { theme.accent() } else { c.tertiary }, 0xff));
                    let edge = p.px(1.5);
                    let inside = Rect { x: mark.x + edge, y: mark.y + edge, width: mark.width - 2 * edge, height: mark.height - 2 * edge };
                    p.fill(inside, 6.5, tint(c.card, 0xff));
                    if *on {
                        p.fill(Rect { x: mark.x + p.px(4.), y: mark.y + p.px(4.), width: p.px(8.), height: p.px(8.) }, 4., tint(theme.accent(), 0xff));
                    }
                    let x = r.x + p.px(10. + 16. + 8.);
                    let w = (r.x + r.width - p.px(10.) - x).max(0);
                    p.text(Rect { x, y: r.y + p.px(8.), width: w, height: p.px(20.) }, title, Style::Quiet, Align::Start, c.label);
                    for (n, said) in lines_of(line, Style::Note, w, 2, scale).iter().enumerate() {
                        p.text(Rect { x, y: r.y + p.px(29.) + p.px(16.) * n as i32, width: w, height: p.px(16.) }, said, Style::Note, Align::Start, c.secondary);
                    }
                }
                Part::Rule => p.fill(*r, 0., theme.edge()),
                Part::Swatch(hue, chosen) => {
                    let spot = Spot::Colour(*hue);
                    if focused(&spot) {
                        the::ring(&mut p, *r, r.width as f64 / 2. / scale, theme);
                    }
                    // The one it has in a ring of the label's ink, around it.
                    let quiet = self.on_its_way(Control::Colour).is_some() || self.held(&spot);
                    if *chosen {
                        p.fill(*r, r.width as f64 / 2. / scale, tint(if quiet { c.tertiary } else { c.label }, 0xff));
                    } else if lit(&spot) {
                        p.fill(*r, r.width as f64 / 2. / scale, theme.over());
                    }
                    let edge = p.px(3.);
                    let dot = Rect { x: r.x + edge, y: r.y + edge, width: r.width - 2 * edge, height: r.height - 2 * edge };
                    p.fill(dot, dot.width as f64 / 2. / scale, tint(c.card, 0xff));
                    match hue {
                        Some(hue) => {
                            let (ink, _) = theme.hue(*hue);
                            p.fill(dot, dot.width as f64 / 2. / scale, tint(ink, 0xff));
                        }
                        // None: a ring of the tile's face, with a stroke across.
                        None => {
                            p.fill(dot, dot.width as f64 / 2. / scale, theme.over());
                            the::edge(&mut p, dot, dot.width as f64 / 2. / scale, theme.edge());
                            p.sized(Rect { x: dot.x + (dot.width - p.px(10.)) / 2, width: p.px(10.), ..dot }, Icon::Close, 9., c.tertiary);
                        }
                    }
                }
                Part::ShowsGround => {
                    the::segment_ground(&mut p, *r, theme);
                    if focused(&Spot::Shows(false)) || focused(&Spot::Shows(true)) {
                        the::ring(&mut p, *r, 8., theme);
                    }
                }
                Part::Shows(used, on) => {
                    let hover = lit(&Spot::Shows(*used));
                    if *on {
                        the::segment_chosen(&mut p, *r, theme);
                    } else if hover || focused(&Spot::Shows(*used)) {
                        p.fill(*r, the_scale::HIGHLIGHT, theme.over());
                    }
                    p.text(*r, SHOWS[usize::from(*used)], Style::Quiet, Align::Center, if *on || hover { c.label } else { c.secondary });
                }
                Part::Switch(spot, on) => the::switch(&mut p, *r, *on, Face_::hover(lit(spot)).focused(focused(spot)).off(self.held(spot)), theme),
                Part::Empty(words) => {
                    let at = the::empty_at(*r, words, None, scale);
                    p.sized(at.icon, Icon::Agent, 24., c.tertiary);
                    for (line, said) in &at.lines {
                        p.text(*line, said, Style::Quiet, Align::Center, c.secondary);
                    }
                }
                Part::InstallRow(agent, line, button) => {
                    let button_w = button.map_or(0, |words| crate::app::welcome::install_button_wide(words, scale));
                    let row = crate::app::welcome::install_row_at(Rect { height: 0, ..*r }, line, button_w, scale);
                    let spot = Spot::CopyLine(*agent);
                    crate::app::welcome::paint_install_row(&mut p, &row, *agent, self.was_copied(&spot), lit(&spot) || focused(&spot), theme);
                }
                Part::CopyLine(_) => {}
            }
        }
        if !matches!(p.marks.last(), Some(Mark::Clip(None))) {
            p.marks.push(Mark::Clip(None));
        }
        caret
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let layout = self.lay_out(size, scale);
        let mut out = String::new();
        let _ = writeln!(out, "agents page {}", layout.sheet);
        let Some(section) = self.section() else { return out };
        let computer = &section.computer;
        let focused = |spot: &Spot| if self.focus.as_ref() == Some(spot) { " focused" } else { "" };
        for &(at, r) in &layout.tabs {
            let _ = writeln!(out, "agents-tab {} {r}{} | {}", self.sections[at].computer, if at == self.tab { " chosen" } else { "" }, self.sections[at].titled(self.sections[at].updatable().len()));
        }
        // Its part of the head.
        if let Some(r) = layout.rect(self, &Spot::Refresh) {
            let _ = writeln!(out, "button agents-refresh {r}{}", focused(&Spot::Refresh));
        }
        if let Some(words) = section.checked().map(|read| super::checked_words(read, limits::now())) {
            let _ = writeln!(out, "agents-checked {}{} | {words}", computer, if layout.page_head.spots.rect(page::Part::Bit(0)).is_some() { "" } else { " hidden" });
        }
        if let Some(r) = layout.rect(self, &Spot::UpdateAll) {
            let words = HeadWords::of(self, layout.page_head.rect, scale).update.unwrap_or_default();
            let look = if self.update_look() == Look::Primary { "" } else { " plain" };
            let _ = writeln!(out, "button agents-update-all {computer} {r}{}{}{look} | {words}", if self.waits(&Spot::UpdateAll) { " pressed" } else { "" }, focused(&Spot::UpdateAll));
        }
        if let Some(r) = layout.rect(self, &Spot::UpdateWhere) {
            let _ = writeln!(out, "button agents-update-where {computer} {r}{}", focused(&Spot::UpdateWhere));
        }
        out.push_str(&self.describe_going(&layout));
        if layout.printed.is_some() {
            return out;
        }
        if let Some(laid) = &layout.elsewhere {
            out.push_str(&self.describe_elsewhere(laid));
            return out;
        }
        for lacking in &layout.lacking {
            out.push_str(&self.describe_lacking(lacking));
        }
        if layout.earlier.is_some() {
            let what = if section.unread { "agents-reading" } else { "agents-earlier" };
            let _ = writeln!(out, "{what} {computer} | {}", Agents::without_profiles(section));
            return out;
        }
        let ends = |profile: &Profile| -> String {
            if let Some((_, tone, words)) = self.row_left(section, &profile.id) {
                let tone = match tone {
                    Tone::Warning => "low",
                    Tone::Error => "out",
                    _ => "plain",
                };
                return format!("{tone} {words}");
            }
            match section.connection.reading(&profile.id) {
                Some(Told::Problem(Problem::SignedOut)) => "sign-in".to_owned(),
                _ => String::new(),
            }
        };
        if let (Some(r), Some(adding)) = (layout.making, &self.adding) {
            let name = adding.name.value.trim();
            let title = if name.is_empty() { adding.agent.title().to_owned() } else { format!("{} · {name}", adding.agent.title()) };
            let _ = writeln!(out, "agents-new {computer}.{} {r} chosen | {title} | New profile", adding.agent.name());
        }
        for (pick, r) in &layout.rows {
            let chosen = if self.chosen.as_ref() == Some(pick) { " chosen" } else { "" };
            match pick {
                Pick::Profile(id) => {
                    let Some(profile) = section.profile(id) else { continue };
                    let update = section.marked(profile).map(|marked| format!(" {}", marked.word())).unwrap_or_default();
                    let _ = writeln!(out, "agents-account {computer}.{id} {r}{chosen}{update} | {} | {} | {}", profile.title, self.second_line(section, pick), ends(profile));
                    if let Some(b) = layout.row_sign_in(self, id, *r) {
                        let _ = writeln!(out, "button agents-row-sign-in {computer}.{id} {b}");
                    }
                }
                Pick::Missing(agent) => {
                    let _ = writeln!(out, "agents-missing {computer}.{} {r}{chosen} | {} | {}", agent.name(), agent.title(), self.second_line(section, pick));
                }
            }
        }
        if let Some(r) = layout.rect(self, &Spot::Add) {
            let _ = writeln!(out, "button agents-add {computer} {r}");
        }
        if let Some(r) = layout.rect(self, &Spot::More) {
            let _ = writeln!(out, "button agents-more {computer} {r}");
        }
        for problem in &section.problems {
            let _ = writeln!(out, "agents-problem {computer} | {problem}");
        }
        if let Some(none) = section.no_agent() {
            let _ = writeln!(out, "agents-none {computer} | {none}");
        }
        let name = match &self.chosen {
            Some(Pick::Profile(id)) => format!("{computer}.{id}"),
            Some(Pick::Missing(agent)) => format!("{computer}.{}", agent.name()),
            None => computer.clone(),
        };
        if let Some(adding) = &self.adding {
            let _ = writeln!(out, "agents-form add {computer} | New profile{}", if self.adding_sent() { " | sending" } else { "" });
            let _ = adding;
        } else if let Some(id) = &self.removing {
            let title = section.profile(id).map(|profile| profile.title.clone()).unwrap_or_default();
            let _ = writeln!(out, "agents-question remove {computer}.{id} | Remove {title}?");
        } else if let Some(profile) = self.chosen_profile() {
            let _ = writeln!(out, "agents-detail {name} | {}", profile.title);
        }
        // The version and what is said of it as they are laid out: none
        // that has no room.
        let version = layout.top.iter().chain(&layout.parts).find_map(|(part, r)| match part {
            Part::Version(words) => Some((words.as_str(), *r)),
            _ => None,
        });
        let state = layout.top.iter().chain(&layout.parts).find_map(|(part, r)| match part {
            Part::State(words, _) => Some((words.as_str(), *r)),
            _ => None,
        });
        if version.is_some() || state.is_some() {
            let r = match (version, state) {
                (Some((_, a)), Some((_, b))) => Rect { x: a.x.min(b.x), y: a.y.min(b.y), width: (a.x + a.width).max(b.x + b.width) - a.x.min(b.x), height: (a.y + a.height).max(b.y + b.height) - a.y.min(b.y) },
                (Some((_, r)), None) | (None, Some((_, r))) => r,
                (None, None) => unreachable!(),
            };
            let _ = writeln!(out, "agents-version {name} {r} | {} | {}", version.map_or("", |(words, _)| words), state.map_or("", |(words, _)| words));
        }
        let told = self.chosen_id().and_then(|id| self.reading(id));
        let clock = (limits::now(), new_tab::offset());
        for (part, r) in layout.top.iter().chain(&layout.parts).chain(&layout.foot) {
            match part {
                Part::Caption(words) => _ = writeln!(out, "agents-caption {name} | {words}"),
                Part::Window(at) => {
                    if let Some(Told::Left(usage, _)) = &told
                        && let Some(window) = usage.windows.get(*at)
                    {
                        let _ = writeln!(out, "agents-window {name} {r} {}", limits::describe(window, clock, self.used));
                    }
                }
                Part::Words(words, ink, _) => {
                    let kind = match ink {
                        Ink::Blocked => "refused",
                        _ => "says",
                    };
                    let _ = writeln!(out, "agents-{kind} {name} | {words}");
                }
                Part::Label(_) | Part::Rule | Part::ShowsGround | Part::Tile(..) | Part::Name(..) | Part::Version(_) | Part::State(..) => {}
                // A variable of a computer that changes none, by its name; its
                // value, dotted.
                Part::Variable(variable) if variable.is_empty() => {}
                Part::Variable(variable) => {
                    let is_row = layout.parts.iter().any(|(part, at)| matches!(part, Part::Variable(_)) && at.y == r.y && at.x > r.x);
                    let dotted = if is_row { " dotted" } else { "" };
                    let _ = writeln!(out, "agents-variable {name} {variable} {r}{dotted} | {variable}");
                }
                Part::Eye(at, open) => {
                    let spot = Spot::Eye(*at);
                    let held = if self.held(&spot) { " held" } else { "" };
                    let _ = writeln!(out, "button agents-eye {name} {} {r}{}{held} | {}", self.row_word(*at), if *open { " open" } else { "" }, if *open { "Hide" } else { "Show" });
                }
                Part::Cross(at) => {
                    let spot = Spot::Unset(*at);
                    let held = if self.held(&spot) { " held" } else { "" };
                    let _ = writeln!(out, "button agents-unset {name} {} {r}{held} | ×", self.row_word(*at));
                }
                Part::Asks(at) => _ = writeln!(out, "agents-question remove-variable {name} {} {r} | Remove this key?", self.row_word(*at)),
                Part::Saved(kept) => {
                    let what = match kept {
                        Kept::Field(control) => control.word().to_owned(),
                        Kept::Variable(variable, Half::Name) => format!("env-name {variable}"),
                        Kept::Variable(variable, Half::Value) => format!("env-value {variable}"),
                    };
                    let _ = writeln!(out, "agents-saved {name} {what} {r} | {SAVED}");
                }
                Part::AgentChip(agent, chosen) => {
                    let spot = Spot::FormAgent(*agent);
                    let _ = writeln!(out, "button agents-new-agent {computer}.{} {r}{}{} | {}", agent.name(), if *chosen { " chosen" } else { "" }, focused(&spot), agent.title());
                }
                Part::Choice(who, title, line, on) => {
                    let spot = Spot::FormSignIn(who.clone());
                    let _ = writeln!(out, "button agents-new-sign-in {computer}.{who} {r}{}{} | {title} | {line}", if *on { " chosen" } else { "" }, focused(&spot));
                }
                Part::Swatch(hue, chosen) => {
                    let spot = Spot::Colour(*hue);
                    let colour = hue.and_then(|hue| crate::profiles::COLOURS.get(hue)).copied().unwrap_or("none");
                    let held = if self.held(&spot) { " held" } else { "" };
                    let _ = writeln!(out, "button agents-colour {name} {colour} {r}{}{held}{} | {colour}", if *chosen { " chosen" } else { "" }, focused(&spot));
                }
                Part::Empty(words) => _ = writeln!(out, "agents-empty {name} {r} | {words}"),
                Part::InstallRow(agent, line, _) => _ = writeln!(out, "agents-install {name} {} {r} | {line}", agent.name()),
                Part::CopyLine(agent) => {
                    let spot = Spot::CopyLine(*agent);
                    let copied = if self.was_copied(&spot) { " copied" } else { "" };
                    let _ = writeln!(out, "button agents-copy-line {name} {} {r}{copied}{} | {}", agent.name(), focused(&spot), if copied.is_empty() { "Copy" } else { "Copied" });
                }
                Part::Shows(used, on) => {
                    let spot = Spot::Shows(*used);
                    let _ = writeln!(out, "button agents-{} {name} {r}{}{} | {}", spot.word(), if *on { " chosen" } else { "" }, focused(&spot), SHOWS[usize::from(*used)]);
                }
                Part::Switch(spot, on) => {
                    let held = if self.held(spot) { " held" } else { "" };
                    let _ = writeln!(out, "button agents-{} {name} {r} {}{held}{} | Show in Pickers", spot.word(), if *on { "on" } else { "off" }, focused(spot));
                }
                Part::Button(spot, words, _) => {
                    let pressed = if self.waits(spot) { " pressed" } else if self.was_copied(spot) { " copied" } else { "" };
                    let held = if self.held(spot) { " held" } else { "" };
                    let _ = writeln!(out, "button agents-{} {name} {r}{pressed}{held}{} | {words}", spot.word(), focused(spot));
                }
                Part::Field(control, hint) => {
                    let value = self.field_of(*control).map(|field| field.value.clone()).unwrap_or_default();
                    // A row's fields by its name; a value dotted, or typed,
                    // which says that Return saves it; one refused, marked.
                    let (word, row) = match Agents::env_field(*control) {
                        Some((at, _)) => (format!("{} {}", control.word(), self.row_word(at)), Some(at)),
                        None => (control.word().to_owned(), None),
                    };
                    let mut marks = String::new();
                    if let Some(at) = row {
                        if matches!(control, Control::EnvValue(_)) && self.dotted(at) {
                            marks.push_str(" dotted");
                        }
                        if self.focus == Some(Spot::Field(*control)) && matches!(control, Control::EnvValue(_)) && self.typing_value(at) {
                            marks.push_str(" return-saves");
                        }
                        if self.env_refused(*control) {
                            marks.push_str(" refused");
                        }
                    }
                    // What stands in it quietly while it is empty.
                    if value.is_empty() && !hint.is_empty() && !marks.contains(" dotted") {
                        let _ = writeln!(out, "agents-hint {word} | {hint}");
                    }
                    let sending = if self.on_its_way(*control).is_some() { " sending" } else if self.held(&Spot::Field(*control)) { " held" } else { "" };
                    // Where the caret is, or what is selected, while it is in it.
                    let caret = self.field_of(*control).map(|field| field.describe()).unwrap_or_default();
                    let caret = if self.focus == Some(Spot::Field(*control)) { caret } else { String::new() };
                    let value = if marks.contains(" dotted") { DOTS.to_owned() } else { value };
                    let _ = writeln!(out, "agents-field {word} {r}{}{caret}{sending}{marks} | {value}", focused(&Spot::Field(*control)));
                }
                Part::Select(control, words) => {
                    let spot = part.spot().unwrap_or(Spot::Select(*control));
                    let sending = if self.on_its_way(*control).is_some() { " sending" } else if self.held(&spot) { " held" } else { "" };
                    let _ = writeln!(out, "agents-select {} {r}{}{sending} | {words}", control.word(), focused(&spot));
                }
            }
        }
        if let Some(focus) = &self.focus {
            let row = match focus {
                Spot::Field(control) => Agents::env_field(*control).map(|(at, _)| at),
                Spot::Eye(at) | Spot::Unset(at) | Spot::KeyRemove(at) | Spot::KeyKeep(at) => Some(*at),
                _ => None,
            };
            match row {
                Some(at) => _ = writeln!(out, "agents-focus {} {}", focus.word(), self.row_word(at)),
                None => _ = writeln!(out, "agents-focus {}", focus.word()),
            }
        }
        out
    }
}

/// The face of what is typed in a field: fixed-width for arguments.
fn face(control: Control) -> Style {
    if matches!(control, Control::Arguments | Control::Program | Control::NewArguments | Control::NewProgram | Control::NewHome | Control::EnvName(_) | Control::EnvValue(_)) { Style::Mono } else { Style::Quiet }
}

fn ink_of(ink: Ink, theme: &Theme) -> Rgb {
    let c = &theme.chrome;
    match ink {
        Ink::Label => c.label,
        Ink::Secondary => c.secondary,
        Ink::Tertiary => c.tertiary,
        Ink::Done => theme.status_label("done"),
        Ink::Blocked => theme.status_label("blocked"),
    }
}

/// A tile, its colours halved where its agent is not installed.
fn draw_tile(p: &mut Paint<'_, '_>, at: Rect, agent: Option<Agent>, dim: bool, theme: &Theme) {
    let from = p.marks.len();
    marks::tile(p, at, agent, theme);
    if dim {
        for mark in &mut p.marks[from..] {
            match mark {
                Mark::Rect { color, .. } => color[3] = (u16::from(color[3]) * 6 / 10) as u8,
                Mark::Icon { color, .. } => color[3] = 0x99,
                _ => {}
            }
        }
    }
}

/// A button: plain on the tile's ground, the main action's blue, or red.
fn draw_button(p: &mut Paint<'_, '_>, r: Rect, words: &str, look: Look, lit: bool, focused: bool, theme: &Theme) {
    use crate::app::look::{self as the, Kind, State};
    let kind = match look {
        Look::Plain => Kind::Plain,
        Look::Primary => Kind::Main,
        Look::Danger => Kind::Danger,
    };
    let (icon, words) = the::signed(words);
    the::button(p, r, words, icon, kind, State::hover(lit).focused(focused), theme);
}

#[cfg(test)]
mod tests {
    use super::super::tests::{profile, version};
    use super::*;
    use crate::app::connection::Connection;
    use crate::usage::{Kind, Usage, Window};

    /// The lab: Claude Code Personal 12% and Work 81%, Codex 59% and behind,
    /// Pi on its own key, Antigravity signed out, OpenCode not installed.
    pub(super) fn lab() -> Agents {
        let now = limits::now();
        let window = |kind, scope: &str, used, resets| Window { kind, scope: scope.into(), used, resets: Some(now + resets), binds: false };
        let usage = |plan: &str, used: f32| Told::Left(Usage { plan: plan.into(), windows: vec![window(Kind::FiveHours, "", 10., 10_000), window(Kind::Week, "", used, 300_000), window(Kind::Week, "Opus", 6., 300_000)], ..Default::default() }, Some(1));
        let connection = Connection::default();
        connection.keep("claude", Some(usage("Max", 88.)), Some(version("2.1.352", "2.1.352", "current", "/opt/homebrew/bin/claude", "", false)));
        connection.keep("claude@work", Some(usage("Max", 19.)), Some(version("2.1.352", "2.1.352", "current", "/opt/homebrew/bin/claude", "", false)));
        connection.keep("codex", Some(usage("Plus", 41.)), Some(version("0.178.0", "0.179.0", "behind", "/usr/local/bin/codex", "/usr/local/bin/codex update", true)));
        connection.keep("pi", Some(Told::Problem(Problem::Unsupported)), Some(version("1.9.0", "1.10.0", "behind", "/pi", "npm i -g pi", false)));
        connection.keep("agy", Some(Told::Problem(Problem::SignedOut)), Some(version("1.6.0", "1.6.0", "current", "/agy", "", false)));
        let profiles = vec![profile("claude", Agent::Claude, ""), profile("claude@work", Agent::Claude, "~/.config/moonship/homes/claude-work"), profile("codex", Agent::Codex, ""), profile("pi", Agent::Pi, ""), profile("agy", Agent::Antigravity, "")];
        let mut here = Section::new("local".into(), "This Mac".into(), connection, Some(profiles));
        here.versions = true;
        here.file = "/h/.config/moonship/profiles".into();
        let there = Section::new("studio".into(), "studio".into(), Connection::default(), Some(vec![profile("claude", Agent::Claude, "")]));
        Agents::new(vec![here, there], super::super::Show::First)
    }

    fn px_of(points: f64, scale: f64) -> i32 {
        (points * scale).round() as i32
    }

    fn apart(one: &Rect, other: &Rect) -> bool {
        one.x + one.width <= other.x || other.x + other.width <= one.x || one.y + one.height <= other.y || other.y + other.height <= one.y
    }

    #[test]
    fn what_is_in_sight_stays_where_it_is_as_what_its_plan_has_left_comes_above_it() {
        let mut page = lab();
        page.choose(Pick::Profile("claude@work".into()));
        let connection = page.sections[0].connection.clone();
        let (left, version) = (connection.reading("claude@work"), connection.version("claude@work"));
        let arguments = || Some(Spot::Field(Control::Arguments));
        // In a window this high and scrolled by `top`, the plan's windows and
        // the version come: where its arguments stand before and after, in
        // points.
        let mut come = |scale: f64, (high, top): (f64, f64), hover: Option<Spot>, focus: Option<Spot>| {
            let size = ((1000. * scale) as usize, (high * scale) as usize);
            page.inside = Some(crate::app::settings_screen::Place::of(crate::app::settings_screen::Section::Profiles, size, scale));
            connection.keep("claude@work", None, None);
            (page.detail_top, page.hover, page.focus) = (top, hover, focus);
            page.note_place(&page.lay_out(size, scale), scale);
            let stands = |page: &Agents| f64::from(page.lay_out(size, scale).rect(page, &Spot::Field(Control::Arguments)).unwrap().y) / scale;
            let was = stands(&page);
            connection.keep("claude@work", left.clone(), version.clone());
            page.stand_still(size, scale);
            (was, stands(&page))
        };
        for scale in [1., 2.] {
            let (was, is) = come(scale, (360., 60.), None, None);
            assert!((was - is).abs() < 1., "@{scale}: {was} then {is}");
            // So does the control under the pointer, and the one that has the
            // keys: at the top too, and where the page ends far over the
            // window's end.
            for place in [(360., 60.), (720., 0.), (1400., 0.)] {
                for (hover, focus) in [(arguments(), None), (None, arguments())] {
                    let (was, is) = come(scale, place, hover, focus);
                    assert!((was - is).abs() < 1., "@{scale} {place:?}: {was} then {is}");
                }
            }
            // With neither they come in sight at the top: what is under them
            // goes down.
            let (was, is) = come(scale, (360., 0.), None, None);
            assert!(is - was >= 60., "@{scale}: {was} then {is}");
        }
    }

    #[test]
    fn the_page_in_settings_keeps_its_list_292_wide_its_jobs_in_the_heads_and_nothing_overlaps_in_any_window() {
        let mut page = lab();
        for chosen in ["claude@work", "codex", "pi", "agy"] {
            page.choose(Pick::Profile(chosen.into()));
            for scale in [1., 2.] {
                for (width, height) in [(1360., 850.), (1280., 800.), (900., 700.), (700., 600.), (480., 600.), (320., 480.)] {
                    let size = ((width * scale) as usize, (height * scale) as usize);
                    // In Settings, as it is laid out there, and alone.
                    for inside in [Some(crate::app::settings_screen::Place::of(crate::app::settings_screen::Section::Profiles, size, scale)), None] {
                    page.inside = inside;
                    let layout = page.lay_out(size, scale);
                    let said = format!("{chosen} {width}×{height}@{scale} {}", if inside.is_some() { "in Settings" } else { "alone" });
                    let points = |r: Rect| (f64::from(r.width) / scale).round();
                    if width >= 1000. && inside.is_some() {
                        assert_eq!(points(layout.list), 292., "{said}");
                        // Check Again and New Profile in the head's row.
                        let head = layout.head;
                        for spot in [Spot::Refresh, Spot::Add] {
                            let r = layout.rect(&page, &spot).unwrap_or_else(|| panic!("{said}: no {spot:?}"));
                            assert!(r.y >= head.y && r.y + r.height <= head.y + head.height, "{said}: {spot:?} {r:?}");
                        }
                    }
                    assert!(layout.sheet.x >= 0 && layout.sheet.x + layout.sheet.width <= size.0 as i32 && layout.sheet.y + layout.sheet.height <= size.1 as i32, "{said}");
                    // The head's parts, and the detail's, lie apart, within
                    // the sheet.
                    let mut head: Vec<Rect> = layout.page_head.spots.parts.iter().map(|(_, r)| *r).collect();
                    head.extend(layout.tabs.iter().map(|(_, r)| *r));
                    for (n, part) in head.iter().enumerate() {
                        assert!(part.x >= layout.sheet.x && part.x + part.width <= layout.sheet.x + layout.sheet.width, "{said}: {part:?}");
                        assert!(head[n + 1..].iter().all(|other| apart(part, other)), "{said}: {part:?} {head:?}");
                    }
                    // What scrolls is seen in its view alone, under a
                    // profile's head and over the foot.
                    let view = layout.detail_view;
                    let seen = |r: &Rect| r.y >= view.y && r.y + r.height <= view.y + view.height;
                    let parts: Vec<(&Part, Rect)> = layout.top.iter().chain(layout.parts.iter().filter(|(_, r)| seen(r))).chain(&layout.foot).filter(|(part, r)| r.width > 0 && !matches!(part, Part::Rule | Part::ShowsGround)).map(|(part, r)| (part, *r)).collect();
                    for (n, (part, r)) in parts.iter().enumerate() {
                        assert!(r.x >= layout.detail.x && r.x + r.width <= layout.detail.x + layout.detail.width, "{said}: {part:?} {r:?}");
                        for (other, o) in &parts[n + 1..] {
                            assert!(apart(r, o), "{said}: {part:?} {r:?} over {other:?} {o:?}");
                        }
                    }
                    }
                }
            }
        }
    }

    #[test]
    fn in_a_narrow_window_every_control_of_a_profile_keeps_its_room_and_none_runs_out() {
        let mut page = lab();
        (page.sections[0].setup, page.sections[0].carries) = (true, true);
        let profiles = page.sections[0].profiles.as_mut().unwrap();
        for profile in profiles.iter_mut().filter(|profile| profile.id == "claude@work") {
            profile.name = "Work".into();
            profile.environment = vec!["HTTPS_PROXY".into(), "ANTHROPIC_API_KEY".into()];
        }
        // What is under the page's end counts as well.
        for width in [360., 480., 560., 640., 760., 900.] {
            let (scale, size) = (2., ((width * 2.) as usize, 1600));
            page.inside = Some(crate::app::settings_screen::Place::of(crate::app::settings_screen::Section::Profiles, size, scale));
            page.cancel_add();
            for of in ["claude@work", "pi", "agy", "the form"] {
                if of == "the form" {
                    page.begin_add();
                } else {
                    page.choose(Pick::Profile(of.into()));
                }
                page.refill_env();
                let layout = page.lay_out(size, scale);
                let said = format!("{of} at {width}");
                let end = layout.detail.x + layout.detail.width - px_of(22., scale);
                // What stands in a field is the field's own; a line of words
                // is not as high as its row.
                let own = |part: &Part, r: Rect| match part {
                    Part::Words(..) => Rect { y: r.y + px_of(4., scale), height: r.height - px_of(8., scale), ..r },
                    _ => r,
                };
                // The head and the foot stand; what is between them scrolls.
                for group in [&layout.top, &layout.parts, &layout.foot] {
                    let parts: Vec<(&Part, Rect)> = group.iter().filter(|(part, r)| r.width > 0 && !matches!(part, Part::Rule | Part::ShowsGround | Part::Eye(..) | Part::Saved(_))).map(|(part, r)| (part, own(part, *r))).collect();
                    for (n, (part, r)) in parts.iter().enumerate() {
                        assert!(r.x + r.width <= end, "{said}: {part:?} {r:?} runs out at {end}");
                        if let Part::Field(..) = part {
                            assert!(f64::from(r.width) / scale >= 76., "{said}: {part:?} {r:?}");
                        }
                        if let Part::Button(_, words, _) = part {
                            assert!(r.width >= wide(Style::Entry, words, scale) + px_of(16., scale), "{said}: {part:?} {r:?}");
                        }
                        for (other, o) in &parts[n + 1..] {
                            assert!(apart(r, o), "{said}: {part:?} {r:?} over {other:?} {o:?}");
                        }
                    }
                }
                // Whose it is, by its name, also where the list has tiles.
                if of == "claude@work" {
                    let (_, r) = layout.top.iter().find(|(part, _)| matches!(part, Part::Name(..))).unwrap();
                    assert!(r.width >= wide(Style::Dialog, "Claude Code", scale) + px_of(7., scale) + wide(Style::Task, "Work", scale), "{said}: {r:?}");
                }
            }
        }
    }

    #[test]
    fn the_servers_its_agent_is_given_are_said_whole_in_every_window() {
        let many: Vec<String> = ["a-browser-with-a-long-name", "github", "linear", "postgres"].map(str::to_owned).to_vec();
        let why = "Your organization manages its servers";
        for (width, height) in [(1600., 1000.), (1360., 850.), (1000., 700.), (640., 800.), (480., 800.), (360., 800.)] {
            for scale in [1., 1.25, 2.] {
                let size = ((width * scale) as usize, (height * scale) as usize);
                let mut page = lab();
                page.inside = Some(crate::app::settings_screen::Place::of(crate::app::settings_screen::Section::Profiles, size, scale));
                page.choose(Pick::Profile("claude@work".into()));
                // Nothing is said of it where its computer keeps no such list.
                assert!(page.lay_out(size, scale).rect(&page, &Spot::Servers).is_none());
                page.sections[0].servers = vec![("claude".into(), Given::Servers(many.clone())), ("codex".into(), Given::Servers(vec![])), ("pi".into(), Given::No(why.into()))];
                let mut said = |id: &str| -> Vec<String> {
                    page.choose(Pick::Profile(id.into()));
                    let layout = page.lay_out(size, scale);
                    let button = layout.rect(&page, &Spot::Servers).expect("its Edit…");
                    let at = layout.parts.iter().position(|(part, _)| matches!(part, Part::Label(label) if label == "MCP servers")).expect("its label");
                    let row = layout.parts[at + 1..].iter().take_while(|(part, _)| !matches!(part, Part::Label(_) | Part::Caption(_)));
                    row.filter_map(|(part, r)| match part {
                        Part::Words(words, _, style) => {
                            assert!(wide(*style, words, scale) <= r.width && apart(r, &button) && button.x + button.width <= layout.detail.x + layout.detail.width, "{width}@{scale}: {words} in {r:?} beside {button:?}");
                            Some(words.clone())
                        }
                        _ => None,
                    })
                    .collect()
                };
                let names = said("claude@work");
                let ways = ["a-browser-with-a-long-name, github and 2 more", "a-browser-with-a-long-name and 3 more", "4 servers"];
                assert!(names.len() == 1 && ways.contains(&names[0].as_str()), "{width}@{scale}: {names:?}");
                assert!(width < 1300. || names[0] == ways[0], "{width}@{scale}: {names:?}");
                assert_eq!(said("codex"), ["None"]);
                assert_eq!(said("pi").join(" ").trim_start_matches("None "), why, "{width}@{scale}");
            }
        }
    }

    #[test]
    fn why_something_of_a_profile_was_refused_is_said_whole_in_every_window() {
        let long = "arguments are options, as --chrome: \"resume the work of yesterday\" would be said to the agent on every start";
        for (width, height) in [(1360., 850.), (1000., 700.), (640., 800.), (480., 800.), (360., 800.)] {
            let (scale, size) = (2., ((width * 2.) as usize, (height * 2.) as usize));
            let mut page = lab();
            (page.sections[0].setup, page.sections[0].carries) = (true, true);
            page.inside = Some(crate::app::settings_screen::Place::of(crate::app::settings_screen::Section::Profiles, size, scale));
            // In what the detail has room for, one under the other.
            let whole = |page: &Agents, why: &str| {
                let layout = page.lay_out(size, scale);
                let said: Vec<(&str, bool)> = layout.parts.iter().filter_map(|(part, r)| match part {
                    Part::Words(words, Ink::Blocked, style) => Some((words.as_str(), wide(*style, words, scale) <= r.width && r.x + r.width <= layout.detail.x + layout.detail.width)),
                    _ => None,
                }).collect();
                let words = said.iter().map(|(words, _)| *words).collect::<Vec<_>>().join(" ");
                assert!(words == page.sections[0].said(why) && said.iter().all(|(_, fits)| *fits), "{width} {:?}: {said:?}", page.refused);
            };
            page.choose(Pick::Profile("claude@work".into()));
            for control in [Control::Name, Control::Program, Control::Model, Control::Arguments, Control::Variable, Control::Home, Control::Colour, Control::Shown, Control::Fallback] {
                page.changing = control == Control::Program;
                page.refused = Some((0, "claude@work".into(), control, long.into()));
                whole(&page, long);
            }
            page.changing = false;
            page.begin_add();
            for key in ["name", "program", "arguments", "model", "sign-in", "variable"] {
                page.refused = Some((0, String::new(), Control::Add, format!("{key}: {long}")));
                whole(&page, long);
            }
        }
    }

    #[test]
    fn a_limit_is_said_on_the_page_as_it_was_chosen_and_the_page_chooses_it_for_every_profile() {
        let mut page = lab();
        let size = (2720, 1700);
        page.choose(Pick::Profile("claude@work".into()));
        let described = page.describe(size, 2.);
        assert!(described.contains(" chosen | Left\n") && !described.contains(" chosen | Used\n"), "{described}");
        // Tab from the list still reaches the profile's name first; the two
        // come before the head's own, last.
        let controls = page.controls(&page.lay_out(size, 2.));
        assert_eq!(controls[0], Spot::Field(Control::Name));
        assert_eq!(controls[controls.len() - 3..], [Spot::Shows(false), Spot::Shows(true), Spot::Remove("claude@work".into())]);
        // Chosen elsewhere, the list and the profile's windows say it so.
        page.used = true;
        let described = page.describe(size, 2.);
        for said in ["agents-account local.claude@work ", "agents-account local.codex "] {
            let line = described.lines().find(|line| line.starts_with(said)).unwrap_or_default();
            assert!(line.ends_with(if said.contains("codex") { " | plain 41% used" } else { " | plain 19% used" }), "{line}");
        }
        assert!(described.contains(" | Week | 19% used | resets ") && described.contains(" | Opus week | 6% used | resets ") && !described.contains("% left"), "{described}");
        assert!(described.contains(" chosen | Used\n") && !described.contains(" chosen | Left\n"), "{described}");
        // One used up is said so either way.
        page.sections[0].connection.keep("claude", Some(Told::Left(Usage { plan: "Max".into(), windows: vec![Window { kind: Kind::Week, scope: String::new(), used: 100., resets: None, binds: false }], ..Default::default() }, Some(0))), None);
        let described = page.describe(size, 2.);
        assert!(described.contains(" | out used up\n"), "{described}");
        // It is there whatever is known of the profile's own limits, and
        // says why it could not be kept.
        for id in ["codex", "pi", "agy"] {
            page.choose(Pick::Profile(id.into()));
            assert!(page.describe(size, 2.).contains(&format!("\nbutton agents-shows-left local.{id} ")), "{id}");
        }
        assert!(page.describe(size, 2.).contains(" | For every profile, in the bar and its card too.\n"));
        page.shows_refused = Some("The settings file could not be written.".into());
        let described = page.describe(size, 2.);
        assert!(described.contains("agents-refused local.agy | The settings file could not be written.\n") && !described.contains("For every profile"), "{described}");
    }

    #[test]
    fn another_agent_in_the_form_takes_its_own_usual_sign_in_and_one_on_a_key_has_no_choice() {
        let mut page = lab();
        page.sections[0].setup = true;
        page.begin_add();
        page.choose_agent(Agent::Claude);
        page.choose_sign_in(crate::app::agents::FOLDER);
        page.choose_agent(Agent::Codex);
        let described = page.describe((2720, 1700), 2.);
        assert!(described.contains(" chosen | Share Codex's sign-in | The same account and plan as Codex. Nothing to sign in.\n") && !described.contains("agents-field new-home"), "{described}");
        page.choose_agent(Agent::Pi);
        let described = page.describe((2720, 1700), 2.);
        assert!(!described.contains("agents-new-sign-in"), "{described}");
        assert!(described.contains(" | As Pi signs in by itself\n") && described.contains(" | Pi signs in with a key of its own: give it under Variables.\n"), "{described}");
    }

    #[test]
    fn every_heading_of_a_profile_and_of_the_form_for_one_is_in_title_case() {
        let mut page = lab();
        page.sections[0].carries = true;
        let mut seen = std::collections::BTreeSet::new();
        let mut look = |page: &Agents| {
            let described = page.describe((2720, 3400), 2.);
            seen.extend(described.lines().filter(|line| line.starts_with("agents-caption ")).filter_map(|line| line.split_once(" | ")).map(|(_, heading)| heading.to_owned()));
        };
        for chosen in ["claude@work", "codex", "pi", "agy"] {
            page.choose(Pick::Profile(chosen.into()));
            look(&page);
        }
        page.sections[0].setup = true;
        page.begin_add();
        look(&page);
        for heading in ["Agent", "Profile", "Limits · Max Plan", "Starts With", "Where It Is Named", "When Its Plan Is Used Up"] {
            assert!(seen.contains(heading), "{heading}: {seen:?}");
        }
        assert!(seen.iter().all(|heading| crate::app::settings_screen::titled(heading)), "{seen:?}");
    }

    #[test]
    fn who_is_signed_in_stands_before_the_folder_in_the_profiles_detail_and_nowhere_else() {
        let mut page = lab();
        let connection = page.sections[0].connection.clone();
        // A sign-in of its own says who in its sentence where that has room;
        // under it the folder, cut at its front where it has no room, as in
        // Linux's wider letters, never so that its own name is lost.
        connection.keep_account("claude@work", "w@x.io");
        page.choose(Pick::Profile("claude@work".into()));
        let described = page.describe((2720, 1700), 2.);
        let after = described.split("\nagents-says local.claude@work | Signs in separately · w@x.io\n").nth(1).unwrap_or_default();
        let folder = after.lines().find(|line| line.starts_with("agents-says local.claude@work | ")).unwrap_or_default();
        assert!(folder.ends_with("/claude-work"), "{described}");
        // Where it has none, in a narrower window, who stands before the
        // folder under the buttons.
        connection.keep_account("claude@work", "work@example.com");
        connection.keep_account("claude", "someone@example.com");
        let described = page.describe((1300, 1700), 2.);
        let after = described.split("\nagents-says local.claude@work | Signs in separately\n").nth(1).unwrap_or_default();
        let said: Vec<&str> = after.lines().filter(|line| line.starts_with("agents-says local.claude@work | ")).take(2).collect();
        assert!(said.len() == 2 && said[0].ends_with(" | work@example.com ·") && said[1].ends_with("/claude-work"), "{described}");
        // Of another profile, not; nor in the list.
        assert!(!described.contains("someone@example.com"), "{described}");
        assert_eq!(described.matches("@example.com").count(), 1, "{described}");
        // A profile of the agent's own sign-in: the address alone.
        page.choose(Pick::Profile("claude".into()));
        let described = page.describe((2720, 1700), 2.);
        assert!(described.contains("\nagents-says local.claude | someone@example.com\n") && !described.contains("work@example.com"), "{described}");
        // Nothing told: the row as before.
        page.choose(Pick::Profile("codex".into()));
        assert!(!page.describe((2720, 1700), 2.).contains("@example.com"));
    }

    #[test]
    fn each_row_says_its_plan_or_how_it_signs_in_and_its_version() {
        let page = lab();
        let section = &page.sections[0];
        let said = |id: &str| page.second_line(section, &Pick::Profile(id.into()));
        assert_eq!(said("claude@work"), "Max · 2.1.352");
        assert_eq!(said("codex"), "Plus · 0.178.0 → 0.179.0");
        assert_eq!(said("pi"), "Its own key · 1.9.0 → 1.10.0");
        assert_eq!(said("agy"), "Not signed in · 1.6.0");
        assert_eq!(page.second_line(section, &Pick::Missing(Agent::OpenCode)), format!("Not installed on {}", section.place()));
        let described = page.describe((2720, 1700), 2.);
        assert!(described.contains(" | Claude Code · work | Max · 2.1.352 | plain 81% left\n"), "{described}");
        assert!(described.contains(" | Claude Code | Max · 2.1.352 | low 12% left\n"), "{described}");
        assert!(described.contains("agents-account local.codex ") && described.contains(" update | Codex | Plus · 0.178.0 → 0.179.0 | plain 59% left\n"), "{described}");
        assert!(described.contains("\nbutton agents-row-sign-in local.agy "), "{described}");
        assert!(described.contains("\nbutton agents-update-all local ") && described.contains(" | Update 1 Agent\n"), "{described}");
        assert!(described.contains("\nagents-tab studio ") && described.contains("\nagents-missing local.opencode "), "{described}");
        // In fewer words where the row has no room, the last the shortest.
        let lines = |pick: Pick| page.second_lines(section, &pick);
        assert_eq!(lines(Pick::Profile("codex".into())), ["Plus · 0.178.0 → 0.179.0", "0.178.0 → 0.179.0", "0.178.0"]);
        assert_eq!(lines(Pick::Missing(Agent::OpenCode))[1], "Not installed");
        // A sign-in that ends within days keeps saying so in little room,
        // and one that lasts says nothing of it.
        section.connection.keep_login_ends("claude", new_tab::now() + 86_400);
        section.connection.keep_login_ends("claude@work", new_tab::now() + 20 * 86_400);
        let lines = |pick: &str| page.second_lines(section, &Pick::Profile(pick.into()));
        let ending = lines("claude");
        assert!(ending.len() == 3 && ending[0].starts_with(&format!("{} · ", ending[1])) && ending[1].starts_with(ending[2].as_str()), "{ending:?}");
        assert!(ending[2].starts_with("Sign-in ends ") && ending[2].len() < 21, "{ending:?}");
        assert_eq!(lines("claude@work")[0], "Max · 2.1.352");
    }

    #[test]
    fn the_bars_chips_the_popover_the_page_and_the_picker_draw_an_accounts_ring_and_tile_by_one_function() {
        use crate::app::{
            agent_picker::{AgentPicker, Offers},
            foot::{self, Foot},
            theme::{DARK, LIGHT, OLED},
        };
        let mut page = lab();
        page.choose(Pick::Profile("claude@work".into()));
        let section = &page.sections[0];
        let (connection, profiles) = (section.connection.clone(), section.profiles.clone().unwrap_or_default());
        let mut chips = Foot::default();
        chips.tell("local", foot::plans(&profiles, |id| connection.reading(id), |_| String::new()));
        chips.tell_front(Some(("claude@work".into(), false)));
        chips.lay_out((2720, 1700), 2., None);
        let place = super::super::usage::Place { computer: "local".into(), title: "This Mac".into(), connection: connection.clone(), profiles: Some(profiles.clone()), online: true };
        let popover = super::super::usage::Popover::new(vec![place], 0, None, false, Rect { x: 600, y: 1640, width: 200, height: 40 }, 1630);
        let picker = AgentPicker::lab(connection.clone(), Offers { profiles: Some(profiles.clone()), ..Offers::default() });
        // Each account that tells what it has left: Claude Code, Work, Codex.
        let left = vec![12, 81, 59];
        for theme in [&OLED, &DARK, &LIGHT] {
            let drawn = |draw: &dyn Fn(&mut Vec<Mark<'_>>)| {
                let mut marks = Vec::new();
                draw(&mut marks);
                super::super::rings_and_tiles(&marks, theme, 2.)
            };
            // The bar: the account in front alone, a ring for each limit.
            let (rings, tiles) = drawn(&|marks| chips.marks(None, theme, marks, 2.));
            assert!(!rings.is_empty() && tiles == [Agent::Claude], "the bar: {rings:?} {tiles:?}");
            // The popover's blocks: a tile each; their limits are bars.
            // And the row of the one signed out, with its Sign In… (0.30).
            let tiles = drawn(&|marks| popover.draw((2720, 1700), 2., theme, marks)).1;
            assert!(tiles.starts_with(&[Agent::Claude, Agent::Claude, Agent::Codex]) && tiles.contains(&Agent::Antigravity), "the popover: {tiles:?}");
            // A ring on each row of the list, a tile on each row and atop the
            // chosen account.
            let (rings, tiles) = drawn(&|marks| {
                page.draw((2720, 1700), 2., theme, marks);
            });
            assert_eq!(rings, left, "the page");
            assert!(tiles.iter().filter(|agent| **agent == Agent::Claude).count() >= 3 && tiles.contains(&Agent::OpenCode), "the page: {tiles:?}");
            let (rings, tiles) = drawn(&|marks| {
                picker.draw((2720, 1700), 2., theme, marks);
            });
            assert_eq!(rings, left, "the picker");
            assert!(tiles.starts_with(&[Agent::Claude, Agent::Claude, Agent::Codex]), "the picker: {tiles:?}");
        }
    }

    #[test]
    fn a_value_ends_eight_points_before_saved_while_saved_shows_in_its_field() {
        use super::super::environment::{Half, Kept, Values};
        let long = "https://gateway.example.com/v1/projects/lab/a/long/way/to/the/end/of/the/field/and/past/it";
        let mut page = lab();
        page.sections[0].setup = true;
        page.sections[0].profiles.as_mut().unwrap().iter_mut().find(|profile| profile.id == "claude@work").unwrap().environment = vec!["OPENAI_BASE_URL".into()];
        page.choose(Pick::Profile("claude@work".into()));
        page.values = Some(Values::told(0, "claude@work", vec![("OPENAI_BASE_URL".into(), Some(long.into()))]));
        page.refill_env();
        for scale in [1., 2.] {
            let size = ((1360. * scale) as usize, (850. * scale) as usize);
            let drawn = |page: &Agents| {
                let mut marks = Vec::new();
                page.draw(size, scale, &crate::app::theme::OLED, &mut marks);
                let at = |text: &str| marks.iter().find_map(|mark| match mark {
                    Mark::Label { text: said, x, width, .. } if said == text => Some((*x, i32::from(*width))),
                    _ => None,
                });
                (at(long), at(SAVED))
            };
            page.saved = Some((Kept::Variable("OPENAI_BASE_URL".into(), Half::Value), std::time::Instant::now()));
            let (Some((x, room)), Some((saved, _))) = drawn(&page) else { panic!("no value or Saved at {scale}") };
            // Saved's tick stands 14 points before its word.
            let tick = saved - (14. * scale).round() as i32;
            assert!(x + room + (8. * scale).round() as i32 <= tick, "the value to {} and Saved at {tick}, at {scale}", x + room);
            // Once it has gone, the value has its whole field again.
            page.saved = None;
            let (Some((_, whole)), None) = drawn(&page) else { panic!("no value, or Saved still, at {scale}") };
            assert!(whole > room, "{whole} {room}");
        }
    }

    #[test]
    fn a_path_without_room_keeps_its_last_parts() {
        let path = "~/.config/moonship/homes/claude-work";
        let whole = wide(Style::Code, path, 2.);
        assert_eq!(the::fit_path(path, Style::Code, whole, 2.), path);
        let short = the::fit_path(path, Style::Code, whole - 2, 2.);
        assert!(short.starts_with("…/") && short.ends_with("/homes/claude-work") && wide(Style::Code, &short, 2.) < whole, "{short}");
        assert_eq!(the::fit_path(path, Style::Code, wide(Style::Code, "…/claude-work", 2.), 2.), "…/claude-work");
        // Not even its name: the end of it, never its start.
        assert_eq!(the::fit_path(path, Style::Code, wide(Style::Code, "…ude-work", 2.), 2.), "…ude-work");
    }

    #[test]
    fn a_sentence_that_has_no_room_breaks_after_a_sentence_then_between_words() {
        let words = "Set for every start of this profile. A value is kept on this Mac and not shown again.";
        let room = |text: &str| wide(Style::Note, text, 2.);
        assert_eq!(lines_of(words, Style::Note, room(words), 2, 2.), [words]);
        assert_eq!(lines_of(words, Style::Note, room(words) - 2, 2, 2.), ["Set for every start of this profile.", "A value is kept on this Mac and not shown again."]);
        // Too narrow for a sentence: between words, the last line holding
        // the rest.
        let narrow = lines_of(words, Style::Note, room("Set for every start of"), 2, 2.);
        assert_eq!(narrow.len(), 2);
        assert_eq!(narrow[0], "Set for every start of");
        assert!(narrow[1].starts_with("this profile.") && narrow[1].ends_with("not shown again."), "{narrow:?}");
        assert_eq!(lines_of("Nothing to run at ~/bin/x", Style::Note, room("Nothing"), 1, 2.), ["Nothing to run at ~/bin/x"]);
    }

    #[test]
    fn a_path_under_its_computers_home_is_written_from_its_tilde_and_its_words_begin_with_a_capital() {
        let mut section = Section::new("studio".into(), "studio".into(), Connection::default(), Some(Vec::new()));
        // A computer that does not tell its home: as it is.
        assert_eq!(section.shown("/home/ada/.local/bin/claude"), "/home/ada/.local/bin/claude");
        section.home = "/home/ada".into();
        assert_eq!(section.shown("/home/ada/.local/bin/claude"), "~/.local/bin/claude");
        assert_eq!(section.shown("/home/ada"), "~");
        assert_eq!(section.shown("/home/adam/bin/claude"), "/home/adam/bin/claude");
        assert_eq!(section.shown("~/bin/claude"), "~/bin/claude");
        assert_eq!(section.said("nothing to run at /home/ada/bin/claude-nightly"), "Nothing to run at ~/bin/claude-nightly");
        assert_eq!(section.said(""), "");
    }
}
