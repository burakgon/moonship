//! The Projects page as it is laid out, drawn, said and pressed: a section
//! of Settings, Add Project and a tab for each computer in its head, the
//! projects of the chosen computer on the left and what the chosen one is
//! on the right: a project's head with its "…", its tabs, and the tab
//! shown.
use super::super::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self as the, Kind, State},
    page,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{TextField, visible},
    text_keys,
    theme::{Rgb, Theme, scale},
};
use super::{About, All, Control, Ink, Listed, Pick, ProjectsPage, Section, Told, Var, IGNORES, size};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::time::{SystemTime, UNIX_EPOCH};

mod work;

const WIDE: f64 = 900.;
const HIGH: f64 = 660.;
const MARGIN: f64 = 24.;
const LEAST: f64 = 560.;
const HEAD: f64 = 56.;
const LIST: f64 = 292.;
const LIST_LEAST: f64 = 200.;
/// The list where the page is narrower than `LEAST`: its tiles alone, as
/// Agents has it.
const LIST_TILES: f64 = 62.;
const ROW: f64 = 46.;
const ROW_GAP: f64 = 0.;
const TILE: f64 = 34.;
/// A project's head over its tabs, and the row of its tabs.
const ITEM_HEAD: f64 = 92.;
const TABS_HIGH: f64 = 40.;
const CONTROL: f64 = 28.;
const LABEL: f64 = 172.;
/// A project's tabs have shorter labels: its controls stand nearer.
const LABEL_TAB: f64 = 152.;
const FIELD: f64 = 340.;
/// What the two places new work goes to mean.
const GOES_IN: &str = "The project’s own folder is shared by everything open in it. A new branch gets a folder of its own. The other can still be chosen as it starts.";
/// What the tick under the variables says.
const PORTS: &str = "Give each workspace ports of its own";
/// A colour of the tile, as the Sidebar has them.
const COLORS: [&str; 8] = ["Blue", "Orange", "Purple", "Teal", "Red", "Green", "Pink", "Yellow"];

/// What can be pressed, or hold the keys, on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Tab(usize),
    Row(Pick),
    /// Add Project, in the page's head.
    AddRow,
    /// The head's "…": Add Project where it has no room.
    PageMore,
    /// A tab of a project's page, and the "…" of those with no room.
    Show(usize),
    MoreTabs,
    Field(Control),
    /// A colour of the tile: none for the Sidebar's own choice.
    Color(Option<usize>),
    /// How a folder comes along: off, copy or link; of which repository, by
    /// its place among the project's, as the ones below that have a number.
    Share(u16, String, &'static str),
    Switch(&'static str),
    /// A project's own setting given back to all projects'.
    Follow(&'static str),
    /// The branch new work starts from.
    Start(u16),
    /// What new work starts with (`agent`) or where it goes (`place`),
    /// for all projects or the one shown, in a menu under it (0.31); and
    /// a project's own taken off.
    Default(&'static str),
    ResetDefault(&'static str),
    Eye(usize),
    Unset(usize),
    Tick(String),
    Repo(String),
    /// Add Project: a folder (0), from an address (1), or new (2).
    Mode(u8),
    Ignore(&'static str),
    Private(bool),
    PublishAs(bool),
    Act(Act),
    /// Whether the setup runs before the agent.
    SetupOn(u16),
    /// × of a repository of the project, by its folder.
    TakeOut(String),
    /// A variable's Hidden tick, by its row.
    Hide(usize),
    /// The archived projects in the list, shown or put away (0.31).
    Archived,
}

/// What a button does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Publish,
    PublishNow,
    Cancel,
    Remove,
    UseFound,
    Relocate,
    /// The folder typed, though its repository may be another.
    RelocateAnyway,
    CleanUp,
    CleanUpAll,
    LookAgain,
    Delete,
    Clone,
    Stop(String),
    Dismiss(String),
    TryAgain(String),
    Show(String),
    /// Show in Finder, or in the file manager: a folder a clone left.
    Reveal(String),
    Make,
    OpenFolder,
    Paste,
    /// What a repository's own Git settings run, no longer allowed.
    StopAllowing(u16),
    /// A failed clone's address back in the field, to be corrected.
    EditAddress(String),
    /// Git's own words of a failed clone, shown or folded.
    Details(String),
    /// gh's sign in, in a Terminal of the computer.
    SignIn,
    /// The "…" at the end of a project's head.
    More,
    /// The branch new work starts from, given back to the default.
    ResetStart(u16),
    /// The branch name's pattern, given back to all projects'.
    ResetBranch,
    /// An action of the project in the Edit Actions sheet; a new one.
    EditAction(String),
    AddAction,
    /// What the project's files propose, kept all at once.
    AddFound,
    ImportEnv,
    AddVariable,
    /// What the allowed Git settings run, shown or folded.
    WhatRuns(u16),
    /// A repository found in the project's folder, added to it; without
    /// one, the menu of those it could have.
    AddRepository(Option<String>),
    /// Pinned first in the lists, or not; archived out of them, or back
    /// (0.31).
    Pin,
    Archive,
}

impl Act {
    fn word(&self) -> String {
        match self {
            Act::Publish => "publish".into(),
            Act::PublishNow => "publish-now".into(),
            Act::Cancel => "cancel".into(),
            Act::Remove => "remove".into(),
            Act::UseFound => "use-found".into(),
            Act::Relocate => "relocate".into(),
            Act::RelocateAnyway => "relocate-anyway".into(),
            Act::CleanUp => "clean-up".into(),
            Act::CleanUpAll => "clean-up-all".into(),
            Act::LookAgain => "look-again".into(),
            Act::Delete => "delete".into(),
            Act::Clone => "clone".into(),
            Act::Stop(_) => "stop".into(),
            Act::Dismiss(_) => "dismiss".into(),
            Act::TryAgain(_) => "try-again".into(),
            Act::Show(_) => "show-project".into(),
            Act::Reveal(_) => "reveal".into(),
            Act::Make => "make".into(),
            Act::OpenFolder => "open-folder".into(),
            Act::Paste => "paste".into(),
            Act::StopAllowing(at) => super::nth("stop-allowing", *at),
            Act::EditAddress(_) => "edit-address".into(),
            Act::Details(_) => "details".into(),
            Act::SignIn => "sign-in".into(),
            Act::More => "more".into(),
            Act::ResetStart(at) => super::nth("reset-start", *at),
            Act::ResetBranch => "reset-branch".into(),
            Act::EditAction(_) => "edit-action".into(),
            Act::AddAction => "add-action".into(),
            Act::AddFound => "add-found".into(),
            Act::ImportEnv => "import-env".into(),
            Act::AddVariable => "add-variable".into(),
            Act::WhatRuns(at) => super::nth("what-runs", *at),
            Act::AddRepository(None) => "add-repository".into(),
            Act::AddRepository(Some(folder)) => format!("add-found-{}", seam_name(folder)),
            Act::Pin => "pin".into(),
            Act::Archive => "archive".into(),
        }
    }
}

impl Spot {
    fn pressable(&self) -> bool {
        !matches!(self, Spot::Field(_))
    }
}

/// What the window is to do after an event.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Stay,
    Close,
    /// Remove from Moonship…: the question, over the page, for the project
    /// `root` of the computer at `tab`.
    Remove(usize, String),
    /// Delete, on the list of what can go: what is written in the chats of
    /// the ticked ones is put aside before (`delete_ticked`).
    DeleteTicked,
    /// What has no room, in a menu under it: its words and the word of
    /// each (`more_chosen`).
    Folded(Rect, Vec<(String, &'static str)>),
    /// The branches new work can start from in the repository in a folder,
    /// in a menu under it.
    Start(Rect, String),
    /// A repository goes into the project of a folder, by its own; or the
    /// menu of those it could have opens under its button; or one leaves it.
    AddRepository(String, String),
    OfferRepositories(String, Rect),
    TakeOut(String, super::Its),
    /// The menu of what new work starts with or where it goes: under it,
    /// which, and the project's root (none for all projects).
    Default(Rect, &'static str, Option<String>),
    /// A project's own default taken off: which, and its root.
    ResetDefault(&'static str, String),
    /// Open Folder… on the computer of the tab in front.
    OpenFolder,
    /// A folder of this computer in Finder, or in the file manager.
    Reveal(String),
    /// Signing in to GitHub with gh, in a Terminal of the computer in front.
    SignIn,
    /// The menu of a project's "…", under it: what it holds is the page's
    /// `more_menu`.
    More(Rect),
    /// The Edit Actions sheet of a project of the computer in front: its
    /// root, its name, its own folder's row, and what to show: an action,
    /// or a new one.
    Actions(String, String, crate::app::actions::page::Chosen),
    /// Import .env…: a file to choose.
    ImportEnv,
}

/// How a button looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Plain,
    Primary,
    Quiet,
    Danger,
}

/// A part of the detail, or of its foot.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    /// A project's tile: its colour, its letters; none of either for All.
    Tile(Option<usize>, String),
    Title(String),
    Words(String, Ink, Style),
    Caption(String),
    Label(String),
    Field(Control, String),
    Switch(Spot, bool),
    Swatch(Option<usize>, bool),
    /// The ground of a row of choices, and each choice on it.
    Ground,
    Segment(Spot, String, bool),
    Select(Spot, String),
    Button(Spot, String, Look),
    Eye(usize, bool),
    /// × of what its spot takes away.
    Cross(Spot),
    Column(String),
    Saved,
    Spinner,
    /// A workspace's tick, whether it is ticked, and whether it can be.
    Tick(String, bool, bool),
    /// How far a clone is, in hundredths: below 0 where it is not told.
    Meter(i64),
    Rule,
    Repo(String, bool, String),
    /// A box to tick, with its words beside it (0.31).
    Check(Spot, bool, String),
}

impl Part {
    fn spot(&self) -> Option<Spot> {
        match self {
            Part::Field(control, _) => Some(Spot::Field(*control)),
            Part::Switch(spot, _) | Part::Segment(spot, ..) | Part::Select(spot, _) | Part::Button(spot, ..) => Some(spot.clone()),
            Part::Swatch(hue, _) => Some(Spot::Color(*hue)),
            Part::Eye(at, _) => Some(Spot::Eye(*at)),
            Part::Cross(spot) => Some(spot.clone()),
            Part::Tick(id, _, true) => Some(Spot::Tick(id.clone())),
            Part::Repo(name, ..) => Some(Spot::Repo(name.clone())),
            Part::Check(spot, ..) => Some(spot.clone()),
            _ => None,
        }
    }
}

/// Where the parts of the page lie, in pixels.
pub struct Layout {
    pub sheet: Rect,
    head: Rect,
    /// Add Project in the head's row, or its "…".
    page_head: page::HeadLaid,
    tabs_box: Option<Rect>,
    tabs: Vec<(usize, Rect)>,
    body: Rect,
    list: Rect,
    /// Only tiles in the list.
    tiles: bool,
    rows_view: Rect,
    rows: Vec<(Pick, Rect)>,
    rows_full: i32,
    detail: Rect,
    /// A project's head, which stands still over its tabs: its tile, name,
    /// lines and "…".
    top: Vec<(Part, Rect)>,
    /// The row of a project's tabs, and which of them stand in it.
    parts_row: Option<page::RowLaid>,
    tabs_at: Vec<usize>,
    detail_view: Rect,
    parts: Vec<(Part, Rect)>,
    detail_full: i32,
    foot: Vec<(Part, Rect)>,
    /// For a computer of before 0.29: its sentence, in the body.
    earlier: Option<Rect>,
    /// How many projects are archived, and the row that shows them.
    archived: Option<(usize, Rect)>,
}

impl Layout {
    /// How far the list and the detail can be scrolled: to the end of each.
    fn ends(&self, scale: f64) -> (f64, f64) {
        let end = |full: i32, view: Rect| f64::from((full - view.height).max(0)) / scale;
        (end(self.rows_full, self.rows_view), end(self.detail_full, self.detail_view))
    }

    /// What can be pressed, in the order Tab goes through them.
    fn spots(&self) -> Vec<(Spot, Rect)> {
        let mut spots: Vec<(Spot, Rect)> = Vec::new();
        for &(part, r) in &self.page_head.spots.parts {
            match part {
                page::Part::Plain(0) => spots.push((Spot::AddRow, r)),
                page::Part::More => spots.push((Spot::PageMore, r)),
                _ => {}
            }
        }
        spots.extend(self.tabs.iter().map(|&(at, r)| (Spot::Tab(at), r)));
        spots.extend(self.rows.iter().map(|(pick, r)| (Spot::Row(pick.clone()), *r)));
        if let Some((_, r)) = self.archived {
            spots.push((Spot::Archived, r));
        }
        // A project's "…", its tabs, then what the tab shown holds.
        spots.extend(self.top.iter().filter_map(|(part, r)| part.spot().map(|spot| (spot, *r))));
        if let Some(row) = &self.parts_row {
            for &(part, r) in &row.spots.parts {
                match part {
                    page::Part::Tab(at) => spots.extend(self.tabs_at.get(at).map(|&at| (Spot::Show(at), r))),
                    page::Part::MoreTabs => spots.push((Spot::MoreTabs, r)),
                    _ => {}
                }
            }
        }
        for (part, r) in self.parts.iter().chain(&self.foot) {
            if let Some(spot) = part.spot() {
                spots.push((spot, *r));
            }
        }
        spots
    }

    /// The spot at a pixel: in a column only where its part is in view.
    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        let in_view = |spot: &Spot, r: &Rect| {
            let view = match spot {
                Spot::Row(_) => self.rows_view,
                _ if self.parts.iter().any(|(part, at)| at == r && part.spot().as_ref() == Some(spot)) => self.detail_view,
                _ => self.sheet,
            };
            r.contains(x, y) && view.contains(x, y)
        };
        // An eye before the value it is in.
        let behind = |spot: &Spot| matches!(spot, Spot::Field(Control::EnvValue(_)));
        let spots = self.spots();
        spots.iter().find(|(spot, r)| !behind(spot) && in_view(spot, r)).or_else(|| spots.iter().find(|(spot, r)| in_view(spot, r))).map(|(spot, _)| spot.clone())
    }

    pub(super) fn rect(&self, spot: &Spot) -> Option<Rect> {
        self.spots().into_iter().find(|(s, _)| s == spot).map(|(_, r)| r)
    }
}

fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32
}

/// `words` in lines of `room`, at most `most`, broken between words.
fn lines_of(words: &str, style: Style, room: i32, most: usize, scale: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in words.split(' ') {
        let full = lines.len() >= most.max(1);
        match lines.last_mut() {
            Some(line) if full || wide(style, &format!("{line} {word}"), scale) <= room => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// The detail as rows of a form: a label at the left, a control and what
/// it does at the right; in a narrow detail the label stands above.
struct Form {
    parts: Vec<(Part, Rect)>,
    x: i32,
    w: i32,
    y: i32,
    scale: f64,
    /// How wide the labels' column is, in points.
    label: f64,
}

impl Form {
    fn px(&self, n: f64) -> i32 {
        (n * self.scale).round() as i32
    }

    fn stacked(&self) -> bool {
        self.w < self.px(470.)
    }

    /// How many lines words of up to `most` take here: twice as many where
    /// the form is narrow, so that none is cut there.
    fn most(&self, most: usize) -> usize {
        if self.stacked() { most * 2 + 1 } else { most }
    }

    /// The place of what is `width` wide and stands in the row of the
    /// control at `r`: `gap` to its right, or on a line of its own under
    /// the row where it has no room there.
    fn beside(&mut self, r: Rect, gap: f64, width: i32) -> Rect {
        let x = r.x + r.width + self.px(gap);
        if x + width <= self.x + self.w {
            return Rect { x, width, ..r };
        }
        let (x, w) = self.column();
        let line = Rect { x, y: self.y - self.px(6.), width: width.min(w), height: self.px(CONTROL) };
        self.y = line.y + line.height + self.px(8.);
        line
    }

    /// Where Saved stands of what is kept in the control at `r`: at its
    /// right, or where the form ends with it at the end of its label's line.
    fn state(&self, r: Rect) -> Rect {
        let width = card::saved_wide(self.scale);
        let (x, end) = (r.x + r.width + self.px(10.), self.x + self.w);
        if x + width <= end || !self.stacked() {
            return Rect { x, width, ..r };
        }
        Rect { x: end - width, y: r.y - self.px(22.), width, height: self.px(18.) }
    }

    /// A button in a row of them that begins at `form.y`, at `x`, which is
    /// then where the next one goes: on a further line where the row has no
    /// room for it.
    fn flow(&mut self, x: &mut i32, spot: Spot, words: &str, look: Look) -> Rect {
        if *x > self.x && *x + self.button_wide(words) > self.x + self.w {
            *x = self.x;
            self.y += self.px(CONTROL + 6.);
        }
        let r = self.button(spot, words, look, *x, self.y);
        *x = r.x + r.width + self.px(8.);
        r
    }

    fn push(&mut self, part: Part, r: Rect) {
        self.parts.push((part, r));
    }

    fn caption(&mut self, words: &str) {
        self.y += self.px(22.);
        let r = Rect { x: self.x, y: self.y, width: self.w, height: self.px(20.) };
        self.push(Part::Caption(words.into()), r);
        self.y += self.px(20.);
        let rule = Rect { x: self.x, y: self.y + self.px(4.), width: self.w, height: self.px(1.).max(1) };
        self.push(Part::Rule, rule);
        self.y += self.px(12.);
    }

    /// Words over the whole width, in up to `most` lines.
    fn words(&mut self, words: &str, ink: Ink, style: Style, most: usize) {
        let high = self.px(if matches!(style, Style::Note) { 16. } else { 19. });
        for line in lines_of(words, style, self.w, self.most(most), self.scale) {
            let r = Rect { x: self.x, y: self.y, width: self.w, height: high };
            self.push(Part::Words(line, ink, style), r);
            self.y += high;
        }
        self.y += self.px(6.);
    }

    /// A row: its label, the place of its control `width` wide and `high`
    /// tall, and under the control what it does, or why it was refused.
    fn row(&mut self, label: &str, width: f64, high: f64, said: Option<(String, Ink)>) -> Rect {
        let (cx, cw) = if self.stacked() {
            let r = Rect { x: self.x, y: self.y, width: self.w, height: self.px(18.) };
            self.push(Part::Label(label.into()), r);
            self.y += self.px(22.);
            (self.x, self.w)
        } else {
            let r = Rect { x: self.x, y: self.y + (self.px(high) - self.px(18.)) / 2, width: self.px(self.label) - self.px(12.), height: self.px(18.) };
            self.push(Part::Label(label.into()), r);
            (self.x + self.px(self.label), self.w - self.px(self.label))
        };
        let control = Rect { x: cx, y: self.y, width: self.px(width).min(cw), height: self.px(high) };
        self.y += control.height + self.px(5.);
        if let Some((said, ink)) = said {
            for line in lines_of(&said, Style::Note, cw, self.most(3), self.scale) {
                let r = Rect { x: cx, y: self.y, width: cw, height: self.px(16.) };
                self.push(Part::Words(line, ink, Style::Note), r);
                self.y += self.px(16.);
            }
        }
        self.y += self.px(12.);
        control
    }

    /// A row of a project's New Work: its label and its control, which
    /// says what it does in its tip; under it only why it was refused.
    fn tight(&mut self, label: &str, width: f64, refused: Option<(String, Ink)>) -> Rect {
        let none = refused.is_none();
        let r = self.row(label, width, CONTROL, refused);
        if none {
            self.y -= self.px(9.);
        }
        r
    }

    /// Where the control column begins, and how wide it is.
    fn column(&self) -> (i32, i32) {
        if self.stacked() { (self.x, self.w) } else { (self.x + self.px(self.label), self.w - self.px(self.label)) }
    }

    fn button_wide(&self, words: &str) -> i32 {
        let (icon, words) = the::signed(words);
        wide(Style::Entry, words, self.scale) + self.px(if icon.is_some() { 24. + 21. } else { 24. })
    }

    fn button(&mut self, spot: Spot, words: &str, look: Look, x: i32, y: i32) -> Rect {
        let r = Rect { x, y, width: self.button_wide(words), height: self.px(CONTROL) };
        self.push(Part::Button(spot, words.into(), look), r);
        r
    }
}

/// What a project goes by, for the seam: its folder's name.
fn seam_name(root: &str) -> &str {
    root.rsplit('/').find(|part| !part.is_empty()).unwrap_or(root)
}

impl ProjectsPage {
    /// Why what `key` names was refused, if it was.
    fn refusal(&self, key: &str) -> Option<(String, Ink)> {
        self.refused.as_ref().filter(|(refused, _)| refused == key).map(|(_, why)| (why.clone(), Ink::Blocked))
    }

    /// What is said under a field, a switch or a choice: why it was
    /// refused, else what it does.
    fn says(&self, key: &str, line: String) -> Option<(String, Ink)> {
        match &self.refused {
            Some((refused, why)) if refused == key => Some((why.clone(), Ink::Blocked)),
            _ => Some((line, Ink::Secondary)),
        }
    }

    /// Saved, or a spinner, at the end of what `key` names.
    fn state_of(&self, key: &str) -> Option<Part> {
        if self.under_way(key) {
            return Some(Part::Spinner);
        }
        self.saved.as_ref().filter(|(saved, _)| saved == key).map(|_| Part::Saved)
    }

    /// The page as it is scrolled. What it shows can be shorter now than as
    /// it was scrolled, as workspaces go: its end is then at the foot of its
    /// view, and never above it.
    pub fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let layout = self.lay_out_at((self.list_top, self.detail_top), size, scale);
        let (list, detail) = layout.ends(scale);
        if self.list_top <= list && self.detail_top <= detail {
            return layout;
        }
        self.lay_out_at((self.list_top.min(list), self.detail_top.min(detail)), size, scale)
    }

    /// The page with its list and its detail scrolled to `tops`.
    fn lay_out_at(&self, tops: (f64, f64), size: (usize, usize), scale: f64) -> Layout {
        let (list_top, detail_top) = tops;
        let px = |n: f64| (n * scale).round() as i32;
        let (w, h) = (size.0 as i32, size.1 as i32);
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
        // In Settings, its place there; the crumb's row its head.
        let sheet = self.inside.map_or(Rect { x, y, width, height }, |place| place.area);
        let mut head = Rect { height: self.inside.map_or(px(HEAD), |place| place.head), ..sheet };
        // Add Project at the end of the head's row, before Settings' ×.
        let buttons = head_buttons();
        let page_head = page::head_at(self.inside.map_or(head, |place| place.head_rect(scale)), &page_head(&buttons), scale);
        // Its computers, on a line of their own under the head, as Agents and
        // MCP Servers have them.
        let count = self.sections.len();
        let (mut tabs_box, mut tabs) = (None, Vec::new());
        if count > 1 {
            let natural: Vec<i32> = self.sections.iter().map(|s| wide(Style::Message, &s.title, scale) + px(20.)).collect();
            let need: i32 = natural.iter().sum::<i32>() + px(4.);
            let (line_x, line_y, room) = (sheet.x + px(20.), head.y + head.height + px(4.), sheet.width - px(40.));
            head.height += px(36.);
            let share = (need > room).then(|| (room - px(4.)) / count as i32);
            let mut tx = line_x + px(2.);
            for (at, natural) in natural.iter().enumerate() {
                let width = share.map_or(*natural, |share| share.min(*natural));
                tabs.push((at, Rect { x: tx, y: line_y + px(2.), width, height: px(24.) }));
                tx += width;
            }
            tabs_box = Some(Rect { x: line_x, y: line_y, width: tx - line_x + px(2.), height: px(28.) });
        }
        let body = Rect { x: sheet.x, y: head.y + head.height, width: sheet.width, height: (sheet.y + sheet.height - head.y - head.height).max(0) };
        let mut layout = Layout {
            sheet,
            head,
            page_head,
            tabs_box,
            tabs,
            body,
            list: Rect::default(),
            tiles: body.width < px(LEAST),
            rows_view: Rect::default(),
            rows: Vec::new(),
            rows_full: 0,
            detail: Rect::default(),
            top: Vec::new(),
            parts_row: None,
            tabs_at: Vec::new(),
            detail_view: Rect::default(),
            parts: Vec::new(),
            detail_full: 0,
            foot: Vec::new(),
            earlier: None,
            archived: None,
        };
        let Some(section) = self.section() else { return layout };
        if section.earlier {
            layout.earlier = Some(Rect { x: body.x + px(24.), y: body.y + px(24.), width: body.width - px(48.), height: px(40.) });
            return layout;
        }
        // The list: All Projects, each project, and what can go.
        let list_w = if layout.tiles { px(LIST_TILES) } else { (body.width - px(480.)).clamp(px(LIST_LEAST), px(LIST)) };
        let list = Rect { x: body.x, y: body.y, width: list_w, height: body.height };
        let rows_view = Rect { x: list.x + px(8.), y: list.y + px(8.), width: list.width - px(16.), height: (list.height - px(16.)).max(0) };
        let mut picks = vec![Pick::All];
        // Pinned first; archived ones only while they are shown, last, and
        // the chosen one always (0.31).
        let shown = |p: &&super::Listed| !p.archived || self.show_archived || self.chosen == Pick::Project(p.root.clone());
        let pinned = section.projects.iter().filter(|p| p.pinned && !p.archived);
        let rest = section.projects.iter().filter(|p| !p.pinned && !p.archived);
        let archived = section.projects.iter().filter(|p| p.archived).filter(shown);
        picks.extend(pinned.chain(rest).chain(archived).map(|p| Pick::Project(p.root.clone())));
        // What can go, in its own row after the projects (0.31).
        if !section.projects.is_empty() {
            picks.push(Pick::Cleanup(None));
        }
        let mut ry = rows_view.y - px(list_top);
        for pick in picks {
            layout.rows.push((pick, Rect { x: rows_view.x, y: ry, width: rows_view.width, height: px(ROW) }));
            ry += px(ROW + ROW_GAP);
        }
        // "1 archived · Show", where any is.
        let archived = section.projects.iter().filter(|p| p.archived).count();
        if archived > 0 {
            layout.archived = Some((archived, Rect { x: rows_view.x, y: ry, width: rows_view.width, height: px(28.) }));
            ry += px(28. + ROW_GAP);
        }
        layout.rows_full = ry + px(list_top) - rows_view.y;
        layout.list = list;
        layout.rows_view = rows_view;
        // The detail: a project's head and its tabs stand still over the
        // tab shown, which scrolls.
        let detail = Rect { x: list.x + list.width + px(1.), y: body.y, width: body.width - list.width - px(1.), height: body.height };
        let inner = Rect { x: detail.x + px(24.), y: detail.y, width: (detail.width - px(48.)).max(0), height: detail.height };
        let mut foot = Vec::new();
        let mut view = Rect { x: detail.x, y: detail.y, width: detail.width, height: detail.height };
        let mut form_top = inner.y + px(22.);
        if let Pick::Project(root) = &self.chosen {
            let high = px(ITEM_HEAD).min(detail.height);
            layout.top = self.item_head(section, root, Rect { height: high, ..detail }, scale);
            let mut below = detail.y + high;
            if section.told.contains_key(root) {
                let (at, tabs) = self.part_tabs(section, root);
                let row = page::Row { tabs: &tabs, chosen: at.iter().position(|&at| at == self.showing), ..page::Row::default() };
                layout.tabs_at = at;
                let r = Rect { x: detail.x + px(6.), y: below, width: (detail.width - px(6.)).max(0), height: px(TABS_HIGH) };
                layout.parts_row = Some(page::row_at(r, &row, scale));
                below += r.height;
            }
            view = Rect { y: below, height: (detail.y + detail.height - below).max(0), ..detail };
            form_top = below + px(14.);
        }
        if matches!(self.chosen, Pick::Cleanup(_)) {
            foot = self.cleanup_foot(section, Rect { x: inner.x, y: detail.y + detail.height - px(60.), width: inner.width, height: px(60.) }, scale);
            if !foot.is_empty() {
                view.height -= px(60.);
            }
        }
        let label = if matches!(self.chosen, Pick::Project(_)) { LABEL_TAB } else { LABEL };
        let mut form = Form { parts: Vec::new(), x: inner.x, w: inner.width, y: form_top - px(detail_top), scale, label };
        match &self.chosen {
            Pick::All => self.all_parts(section, &mut form),
            Pick::Project(root) => self.project_parts(section, root, &mut form),
            Pick::Add => self.add_parts(section, &mut form),
            Pick::Cleanup(of) => self.cleanup_parts(section, of.as_deref(), &mut form),
        }
        layout.detail_full = form.y + px(detail_top) - view.y + px(24.);
        layout.parts = form.parts;
        layout.foot = foot;
        layout.detail = detail;
        layout.detail_view = view;
        layout
    }

    /// The head of a detail: its tile, its title, and a line under it.
    fn head(&self, form: &mut Form, tile: Part, title: &str, line: &str, end: Option<(Spot, &str, Look)>) {
        let side = form.px(44.);
        let y = form.y;
        form.push(tile, Rect { x: form.x, y, width: side, height: side });
        let x = form.x + side + form.px(14.);
        let mut room = form.x + form.w - x;
        if let Some((spot, words, look)) = end {
            let bw = wide(Style::Entry, words, form.scale) + form.px(24.);
            let r = Rect { x: form.x + form.w - bw, y: y + form.px(8.), width: bw, height: form.px(CONTROL) };
            form.push(Part::Button(spot, words.into(), look), r);
            room = r.x - form.px(12.) - x;
        }
        form.push(Part::Title(title.into()), Rect { x, y, width: room.max(0), height: form.px(24.) });
        // A folder is cut from its start; a sentence wraps under the title.
        let room = room.max(0);
        let lines = if line.starts_with(['~', '/']) { vec![the::fit_path(line, Style::Message, room, form.scale)] } else { lines_of(line, Style::Message, room, form.most(3), form.scale) };
        let mut below = y + form.px(25.);
        for words in &lines {
            form.push(Part::Words(words.clone(), Ink::Secondary, Style::Message), Rect { x, y: below, width: room, height: form.px(18.) });
            below += form.px(18.);
        }
        form.y = (y + side).max(below) + form.px(14.);
        self.notes(form);
    }

    /// Under a head: settings that do not read, which nothing changes,
    /// said on every page; and what was done last.
    fn notes(&self, form: &mut Form) {
        if let Some(trouble) = self.section().and_then(|section| section.all.as_ref()).map(|all| all.trouble.as_str()).filter(|trouble| !trouble.is_empty()) {
            form.words(trouble, Ink::Blocked, Style::Message, 4);
        }
        if let Some((note, ink)) = &self.note {
            form.words(note, *ink, Style::Message, 3);
        }
    }

    /// Starts with and Goes in: for all projects (`of` none), or for one,
    /// each value marked as the project's own, with Reset, or all
    /// projects'. A project's are read from its computer.
    fn default_rows(&self, form: &mut Form, section: &Section, of: Option<(&str, &str)>, git: bool) {
        let work = if of.is_some() { super::work_of(section) } else { crate::app::settings_screen::work() };
        let rows = [
            ("agent", "Starts with", "The agent a new workspace starts with, at the model and effort its profile sets in Agents. Another can still be chosen as it starts."),
            ("place", "Goes in", GOES_IN),
        ];
        for (key, label, line) in rows {
            if key == "place" && !git {
                continue;
            }
            let (words, own) = work.default_of(of.map(|(root, _)| root), key);
            // A project's says what it does in its tip, as wide as it is.
            let r = match of {
                Some(_) => form.tight(label, f64::from(the::select_wide(&words, form.scale)) / form.scale, None),
                None => form.row(label, 260., CONTROL, Some((line.into(), Ink::Secondary))),
            };
            form.push(Part::Select(Spot::Default(key), words), r);
            let Some((_, name)) = of else { continue };
            Self::mark(form, r, own, name, Spot::ResetDefault(key));
        }
    }

    fn all_parts(&self, section: &Section, form: &mut Form) {
        let all = section.all.clone().unwrap_or_default();
        self.head(form, Part::Tile(None, String::new()), "Defaults for All Projects", &format!("What every project on {} follows unless it says otherwise.", section.place()), None);
        // New work's defaults, Settings › New Work's two rows before 0.31.
        if section.starts.is_some() {
            form.caption("New Work");
            self.default_rows(form, section, None, true);
        }
        if section.all.is_none() {
            form.words("Reading the settings…", Ink::Tertiary, Style::Message, 1);
            return;
        }
        form.caption("Adding Projects");
        let r = form.row("Projects go to", FIELD, CONTROL, self.says(&super::key_of(Control::Projects), "Where Add Project clones and makes a project.".into()));
        self.field(form, Control::Projects, &all.default_projects, r);
        let place = all.place().trim_end_matches('/').to_owned();
        let line = if all.by_owner { format!("Clones go to {place}/github.com/owner/name, as ghq lays them out.") } else { format!("Clones go to {place}/name. On, they go to {place}/github.com/owner/name.") };
        let r = form.row("Folder per owner", 34., 20., self.says("all:by-owner", line));
        self.switch(form, "all:by-owner", all.by_owner, r);
        form.caption("New Workspaces");
        let r = form.row("Folder", FIELD, CONTROL, self.says(&super::key_of(Control::AllWorkspaces), "Each project’s workspaces go in a folder of its own in here.".into()));
        self.field(form, Control::AllWorkspaces, &all.default_workspaces, r);
        let pattern = self.fields.get(&Control::AllBranch).map(|field| field.value.trim().to_owned()).filter(|typed| !typed.is_empty()).unwrap_or_else(|| all.branch_pattern().to_owned());
        let r = form.row("Branch name", FIELD, CONTROL, self.says(&super::key_of(Control::AllBranch), branch_line(&pattern, &all.user)));
        self.field(form, Control::AllBranch, &all.default_branch, r);
        form.caption("Cleanup");
        self.rule_rows(form, &all, None);
        let (x, _) = form.column();
        let y = form.y;
        form.button(Spot::Act(Act::CleanUpAll), "Clean Up Workspaces…", Look::Plain, x, y);
        form.y += form.px(CONTROL + 8.);
    }

    /// The rows of a cleanup rule: of a project where it has `told`, else
    /// of all projects.
    fn rule_rows(&self, form: &mut Form, all: &All, told: Option<&Told>) {
        let follows = " As All Projects have it.";
        let merged = told.and_then(|told| told.merged);
        let on = merged.unwrap_or(all.merged());
        let key = if told.is_some() { "cleanup-merged" } else { "all:cleanup-merged" };
        let line = format!("Proposed once their branch is merged, here or on GitHub.{}", if told.is_some() && merged.is_none() { follows } else { "" });
        let r = form.row("Merged workspaces", 34., 20., self.says(key, line));
        self.switch(form, key, on, r);
        if told.is_some() && merged.is_some() {
            self.follow_button(form, "cleanup-merged", r);
        }
        let control = if told.is_some() { Control::Days } else { Control::AllDays };
        let days = told.and_then(|told| told.days);
        let line = match (told.is_some(), days) {
            (true, None) => format!("Proposed once nothing changed in them that long. 0 is never. Empty follows All Projects: {}.", all.days()),
            _ => "Proposed once nothing changed in them that long. 0 is never.".into(),
        };
        let r = form.row("Untouched for", 80., CONTROL, self.says(&super::key_of(control), line));
        self.field(form, control, &all.days().to_string(), r);
        form.push(Part::Words("days".into(), Ink::Secondary, Style::Quiet), Rect { x: r.x + r.width + form.px(10.), width: form.px(60.), ..r });
        let auto = told.and_then(|told| told.auto);
        let on = auto.unwrap_or(all.auto());
        let key = if told.is_some() { "cleanup-auto" } else { "all:cleanup-auto" };
        let line = format!("Merged ones that hold no work go without asking, once no Terminal is open in them and nothing changed there for a day. Only commits of a workspace’s own count as merged. Off unless you turn it on.{}", if told.is_some() && auto.is_none() { follows } else { "" });
        let r = form.row("Delete by themselves", 34., 20., self.says(key, line));
        self.switch(form, key, on, r);
        if told.is_some() && auto.is_some() {
            self.follow_button(form, "cleanup-auto", r);
        }
    }

    fn follow_button(&self, form: &mut Form, key: &'static str, beside: Rect) {
        let words = "Follow All Projects";
        let r = form.beside(beside, if self.state_of(key).is_some() { 84. } else { 14. }, wide(Style::Entry, words, form.scale) + form.px(16.));
        let r = Rect { y: r.y + (r.height - form.px(24.)) / 2, height: form.px(24.), ..r };
        form.push(Part::Button(Spot::Follow(key), words.into(), Look::Quiet), r);
    }

    fn field(&self, form: &mut Form, control: Control, hint: &str, r: Rect) {
        form.push(Part::Field(control, hint.into()), r);
        if let Some(state) = self.state_of(&super::key_of(control)) {
            form.push(state, form.state(r));
        }
    }

    fn switch(&self, form: &mut Form, key: &'static str, on: bool, r: Rect) {
        form.push(Part::Switch(Spot::Switch(key), on), r);
        if let Some(state) = self.state_of(key) {
            let w = card::saved_wide(form.scale);
            form.push(state, Rect { x: r.x + r.width + form.px(10.), y: r.y, width: w, height: r.height });
        }
    }

    fn project_parts(&self, section: &Section, root: &str, form: &mut Form) {
        let listed = section.listed(root).cloned().unwrap_or_else(|| Listed { root: root.into(), name: seam_name(root).into(), ..Listed::default() });
        let about = section.about.get(root);
        let told = section.told.get(root).cloned();
        let all = section.all.clone().unwrap_or_default();
        let known = matches!(about, Some(Ok(about)) if !about.missing);
        // Its head stands over the tabs (`item_head`); what was said of it
        // comes first under them.
        self.notes(form);
        if let Some((key, why)) = &self.refused
            && key == "remove"
        {
            form.words(why, Ink::Blocked, Style::Message, 3);
        }
        match about {
            // Its head says it is being read (`item_head`).
            None => {}
            Some(Err(why)) => form.words(why, Ink::Blocked, Style::Message, 3),
            Some(Ok(about)) if about.missing => self.missing_parts(form, section, root, about),
            Some(Ok(_)) => {}
        }
        if let Some(private) = self.publishing {
            let user = match about {
                Some(Ok(about)) if !about.user.is_empty() => about.user.clone(),
                _ => "your account".into(),
            };
            form.words(&format!("Makes {} on GitHub under {user} and pushes this project’s branch to it.", crate::review::workspaces::slug(&listed.name)), Ink::Label, Style::Message, 2);
            let (x, _) = form.column();
            let r = form.row("Visible to", 200., CONTROL, self.says("publish", "Private unless you choose Public.".into()));
            self.choices(form, r, &[(Spot::PublishAs(true), "Private", private), (Spot::PublishAs(false), "Public", !private)]);
            let y = form.y;
            let cancel = form.button(Spot::Act(Act::Cancel), "Cancel", Look::Plain, x, y);
            let publish = form.button(Spot::Act(Act::PublishNow), "Publish", Look::Primary, cancel.x + cancel.width + form.px(8.), y);
            if self.under_way("publish") {
                form.push(Part::Spinner, Rect { x: publish.x + publish.width + form.px(8.), width: form.px(16.), ..publish });
            }
            form.y += form.px(CONTROL + 8.);
        }
        let Some(told) = told else {
            if known {
                form.words("Reading its settings…", Ink::Tertiary, Style::Message, 1);
            }
            return;
        };
        let about = match about {
            Some(Ok(about)) => about.clone(),
            _ => About::default(),
        };
        // The tab shown.
        self.work_parts(form, section, root, &listed, &told, &all, &about);
    }

    /// A project's head: its tile, its name, its default branch, its
    /// workspaces and computer under it, its folder and remote under that,
    /// and at its right "…", with what is done to the project.
    fn item_head(&self, section: &Section, root: &str, r: Rect, scale: f64) -> Vec<(Part, Rect)> {
        let px = |n: f64| (n * scale).round() as i32;
        let listed = section.listed(root).cloned().unwrap_or_else(|| Listed { root: root.into(), name: seam_name(root).into(), ..Listed::default() });
        let about = section.about.get(root).and_then(|about| about.as_ref().ok());
        let shown = about.filter(|about| !about.shown.is_empty()).map_or_else(|| section.shown(root), |about| about.shown.clone());
        let remote = about.map(|about| about.remote.clone()).unwrap_or_default();
        // Until the project is read, that it is being read stands where
        // its default branch will: in the head, so the tab under it stays
        // where it is once it has been.
        let default = match section.about.get(root) {
            None => "Reading the project… · ".to_owned(),
            Some(_) => about.filter(|about| !about.default.is_empty()).map(|about| format!("Default branch {} · ", about.default)).unwrap_or_default(),
        };
        let count = match listed.workspaces {
            0 => String::new(),
            1 => "1 workspace · ".to_owned(),
            n => format!("{n} workspaces · "),
        };
        let mut parts = Vec::new();
        let tile = Rect { x: r.x + px(24.), y: r.y + px(26.), width: px(44.), height: px(44.) };
        parts.push((Part::Tile(Some(listed.hue), listed.letters.clone()), tile));
        let dots = Rect { x: r.x + r.width - px(24. + CONTROL), y: tile.y - px(6.), width: px(CONTROL), height: px(CONTROL) };
        parts.push((Part::Button(Spot::Act(Act::More), "⋯".into(), Look::Quiet), dots));
        let mut end = dots.x - px(12.);
        // Remove from Moonship…, answered: on its way.
        if self.under_way("remove") {
            let at = Rect { x: dots.x - px(24.), width: px(16.), ..dots };
            parts.push((Part::Spinner, at));
            end = at.x - px(8.);
        }
        let x = tile.x + tile.width + px(14.);
        let room = (end - x).max(0);
        parts.push((Part::Title(listed.name.clone()), Rect { x, y: tile.y - px(7.), width: room, height: px(24.) }));
        let line = format!("{default}{count}on {}", section.place());
        parts.push((Part::Words(work::fit_words(&line, Style::Message, room, scale), Ink::Secondary, Style::Message), Rect { x, y: tile.y + px(18.), width: room, height: px(18.) }));
        let place = if remote.is_empty() { shown } else { format!("{shown} · {}", remote_shown(&remote)) };
        parts.push((Part::Words(the::fit_path(&place, Style::Message, room, scale), Ink::Tertiary, Style::Message), Rect { x, y: tile.y + px(36.), width: room, height: px(17.) }));
        parts
    }

    /// Its name, colour and mark.
    fn name_parts(&self, form: &mut Form, root: &str, listed: &Listed, told: &Told) {
        let folder_name = seam_name(root).to_owned();
        let r = form.row("Name", FIELD, CONTROL, self.says(&super::key_of(Control::Name), format!("What the list and Search call it. Empty goes by its folder’s name, {folder_name}.")));
        self.field(form, Control::Name, &folder_name, r);
        // Nine of them, on a second line where they have no room on one.
        let (side, each) = (form.px(22.), form.px(28.));
        let a_line = ((form.column().1 + each - side) / each).clamp(1, 9);
        let lines = (9 + a_line - 1) / a_line;
        let r = form.row("Colour", f64::from(a_line) * 28. - 6., f64::from(lines) * 28. - 6., self.says("color", "Its tile and its name in the list. Automatic gives each project its own.".into()));
        let chosen = crate::projects::settings::COLORS.iter().position(|color| *color == told.color);
        for (at, hue) in std::iter::once(None).chain((0..COLORS.len()).map(Some)).enumerate() {
            let at = at as i32;
            form.push(Part::Swatch(hue, chosen == hue), Rect { x: r.x + at % a_line * each, y: r.y + at / a_line * each, width: side, height: side });
        }
        if let Some(state) = self.state_of("color") {
            form.push(state, form.state(Rect { height: side, ..r }));
        }
        let r = form.row("Mark", 96., CONTROL, self.says(&super::key_of(Control::Mark), "The letters on its tile: up to two, or an emoji.".into()));
        self.field(form, Control::Mark, &listed.letters, r);
    }

    /// A project whose folder is not there: where it was found, or a field
    /// for where it is now.
    fn missing_parts(&self, form: &mut Form, section: &Section, root: &str, about: &About) {
        form.words(&format!("Its folder is not there any more: {}.", section.shown(root)), Ink::Blocked, Style::Quiet, 2);
        match &about.found {
            Some(found) => {
                let said = if about.moved {
                    format!("It moved to {}. Use that folder, and Moonship joins its workspaces to it again where Git can.", section.shown(found))
                } else {
                    format!("A copy of the same repository is at {}: the same first commit and origin. Moonship asks before it joins the workspaces to a copy.", section.shown(found))
                };
                form.words(&said, Ink::Secondary, Style::Message, 3);
                let y = form.y;
                let r = form.button(Spot::Act(Act::UseFound), "Use That Folder", Look::Primary, form.x, y);
                if self.under_way("relocate") {
                    form.push(Part::Spinner, Rect { x: r.x + r.width + form.px(8.), width: form.px(16.), ..r });
                }
                form.y += form.px(CONTROL + 10.);
            }
            None => {
                if !about.copies.is_empty() {
                    let copies: Vec<String> = about.copies.iter().map(|copy| section.shown(copy)).collect();
                    form.words(&format!("Copies of the same repository are at {}. Moonship cannot tell which one the project moved to.", copies.join(", ")), Ink::Secondary, Style::Message, 3);
                }
                let r = form.row("Where it is now", FIELD, CONTROL, self.says("relocate", "Type the folder it moved to. Moonship joins its workspaces to it again where Git can.".into()));
                form.push(Part::Field(Control::Moved, "~/Developer/name".into()), r);
                let b = form.beside(r, 8., wide(Style::Entry, "Use This Folder", form.scale) + form.px(24.));
                form.push(Part::Button(Spot::Act(Act::Relocate), "Use This Folder".into(), Look::Plain), b);
            }
        }
        if let Some((key, why)) = &self.refused
            && key == "relocate"
            && about.found.is_some()
        {
            form.words(why, Ink::Blocked, Style::Message, 3);
        }
        // A folder whose repository may be another: only as a person says.
        if let Some((to, differs)) = &self.differs {
            form.words(&format!("{} may hold another repository. {differs} Joined to the wrong one, the workspaces’ commits go there.", section.shown(to)), Ink::Blocked, Style::Message, 4);
            let y = form.y;
            form.button(Spot::Act(Act::RelocateAnyway), "Use It Anyway", Look::Plain, form.x, y);
            form.y += form.px(CONTROL + 10.);
        }
    }

    /// The folders a new workspace can bring along of one repository, and
    /// how.
    fn along_parts(&self, form: &mut Form, at: u16, one: &super::Its, told: &Told, about: &About) {
        let mut rows: Vec<(String, Option<(u64, bool)>)> = about.candidates.iter().map(|(path, bytes, more)| (path.clone(), Some((*bytes, *more)))).collect();
        for (path, _) in &told.shared {
            if !rows.iter().any(|(known, _)| known == path) {
                rows.push((path.clone(), None));
            }
        }
        if rows.is_empty() {
            let of = if one.name.is_empty() { "this project".to_owned() } else { visible(&one.name) };
            form.words(&format!("Nothing Git ignores is in {of} now."), Ink::Tertiary, Style::Message, 1);
        }
        let mut copied = 0u64;
        for (path, sized) in &rows {
            let how = told.shared.iter().find(|(known, _)| known == path).map_or("off", |(_, how)| if how == "link" { "link" } else { "copy" });
            if how == "copy" {
                copied += sized.map_or(0, |(bytes, _)| bytes);
            }
            let y = form.y;
            let (cx, cw) = form.column();
            let mut label_w = if form.stacked() { cw - form.px(3. * 60. + 8.) } else { form.px(form.label) - form.px(12.) };
            let label_x = if form.stacked() { cx } else { form.x };
            // Its choices go under a name that has no room beside them.
            let under = form.stacked() && label_w < form.px(100.);
            if under {
                label_w = cw;
            }
            form.push(Part::Words(the::fit_path(path, Style::Mono, label_w, form.scale), Ink::Label, Style::Mono), Rect { x: label_x, y, width: label_w, height: form.px(18.) });
            let said = sized.map_or_else(|| "Not here now".to_owned(), |(bytes, more)| size(bytes, more));
            form.push(Part::Words(said, Ink::Tertiary, Style::Note), Rect { x: label_x, y: y + form.px(18.), width: label_w, height: form.px(14.) });
            let seg_x = if form.stacked() && !under { cx + cw - form.px(3. * 60.) } else { cx };
            let ground = Rect { x: seg_x, y: y + form.px(if under { 38. } else { 2. }), width: form.px(3. * 60.), height: form.px(CONTROL) };
            let choices = [("off", "Off"), ("copy", "Copy"), ("link", "Link")];
            let parts: Vec<(Spot, &str, bool)> = choices.iter().map(|(word, words)| (Spot::Share(at, path.clone(), word), *words, how == *word)).collect();
            self.choices(form, ground, &parts);
            let key = self.key_in(&format!("share:{path}"), &one.folder);
            if let Some(state) = self.state_of(&key) {
                // Where nothing has room after them, on the line of its size.
                let w = card::saved_wide(form.scale);
                let x = ground.x + ground.width + form.px(10.);
                let r = if x + w <= form.x + form.w { Rect { x, width: w, ..ground } } else { Rect { x: label_x + label_w - w, y: y + form.px(16.), width: w, height: form.px(18.) } };
                form.push(state, r);
            }
            form.y = y + form.px(if under { 78. } else { 40. });
            if let Some((refused, why)) = &self.refused
                && *refused == key
            {
                form.words(why, Ink::Blocked, Style::Note, 2);
            }
        }
        form.y += form.px(4.);
        // What Off, Copy and Link do is in their tooltips (0.31); what
        // costs room on this disk is said here.
        if !about.cheap && copied > 0 {
            form.words(&format!("This disk cannot share blocks, so each copy takes its full size: {} for each new workspace now.", size(copied, false)), Ink::Secondary, Style::Note, 2);
        }
        if !about.cheap && copied > crate::projects::bring::PLAIN_MOST {
            form.words(&format!("Copied byte by byte, {} takes longer than a new workspace waits: Moonship begins none until these are a Link or left out.", size(copied, false)), Ink::Blocked, Style::Note, 3);
        }
    }

    /// What a control does, for its tooltip: Off, Copy and Link of a
    /// folder; the "…" of a project's head.
    fn tip(&self, spot: &Spot) -> Option<String> {
        let cheap = |at: u16| self.nth_of(at).and_then(|one| Some(self.section()?.about.get(&one.folder)?.as_ref().ok()?.cheap)).unwrap_or(false);
        Some(match spot {
            Spot::Share(.., "off") => "Off: a new workspace is without it, and builds or installs it again.".into(),
            Spot::Share(at, _, "copy") if cheap(*at) => "Copy: each workspace gets a folder of its own at almost no cost in room; the copy shares the disk’s blocks until one of the two changes.".into(),
            Spot::Share(.., "copy") => "Copy: each workspace gets a folder of its own. This disk cannot share blocks, so each copy takes its full size.".into(),
            Spot::Share(.., "link") => "Link: a link to this project’s folder. Nothing is copied, but every workspace changes that one folder, and a build in one is seen in all.".into(),
            Spot::Act(Act::More) => format!("More for {}", self.root().and_then(|root| self.section()?.listed(root)).map_or("this project", |listed| listed.name.as_str())),
            Spot::Default("agent") => "The agent a new workspace starts with, at the model and effort its profile sets in Agents. Another can still be chosen as it starts.".into(),
            Spot::Default("place") => GOES_IN.into(),
            Spot::Start(_) => "The branch new work begins from, as it is on its remote where it has one.".into(),
            Spot::TakeOut(_) => "Take Out of This Project".into(),
            Spot::Field(Control::Workspaces) => format!("New workspaces’ folders go in here. Empty follows all projects: {}.", self.section().and_then(|section| section.all.as_ref()).map_or("~/Moonship Workspaces", |all| all.workspaces_place())),
            Spot::PageMore => "More".into(),
            Spot::MoreTabs => "More Tabs".into(),
            _ => return None,
        })
    }

    /// What a tile of a list of tiles is, for its tooltip.
    fn tile_tip(&self, spot: &Spot, layout: &Layout) -> Option<String> {
        match spot {
            Spot::Row(Pick::Project(root)) => self.section()?.listed(root).map(|listed| if listed.missing { format!("{}: its folder is missing", listed.name) } else { listed.name.clone() }),
            Spot::Row(Pick::Cleanup(_)) => Some("Clean up workspaces".into()),
            Spot::Row(_) => Some("Defaults for all projects".into()),
            Spot::Archived => layout.archived.map(|(count, _)| archived_words(count, self.show_archived)),
            _ => None,
        }
    }

    /// A row of choices on one ground, each as wide as its share.
    fn choices(&self, form: &mut Form, r: Rect, choices: &[(Spot, &str, bool)]) {
        form.push(Part::Ground, r);
        let count = choices.len().max(1) as i32;
        let each = (r.width - form.px(4.)) / count;
        for (at, (spot, words, chosen)) in choices.iter().enumerate() {
            let s = Rect { x: r.x + form.px(2.) + each * at as i32, y: r.y + form.px(2.), width: each, height: r.height - form.px(4.) };
            form.push(Part::Segment(spot.clone(), (*words).into(), *chosen), s);
        }
    }

    /// The rows of the variables, an empty one last, and what they are.
    fn env_parts(&self, form: &mut Form) {
        let (x, w) = (form.x, form.w);
        let hides = self.root().and_then(|root| self.section()?.told.get(root)).is_some_and(|told| told.hides);
        let tick_w = if hides { wide(Style::Quiet, "Hidden", form.scale) + form.px(34.) } else { 0 };
        let (mut name_w, cross_w) = ((w * 2 / 5).min(form.px(220.)), form.px(32.));
        let mut value_x = x + name_w + form.px(8.);
        let mut value_w = w - name_w - form.px(8.) - cross_w - tick_w;
        // Where its value has no room beside it, a name stands over it.
        let over = value_w < form.px(110.);
        if over {
            (name_w, value_x, value_w) = (w - cross_w, x, w - tick_w.max(cross_w));
        } else {
            form.push(Part::Column("Name".into()), Rect { x, y: form.y, width: name_w, height: form.px(14.) });
            form.push(Part::Column("Value".into()), Rect { x: value_x, y: form.y, width: value_w, height: form.px(14.) });
            form.y += form.px(20.);
        }
        for (at, row) in self.env.iter().enumerate() {
            let field = super::field_at(at);
            let mut y = form.y;
            form.push(Part::Field(Control::EnvName(field), "NAME".into()), Rect { x, y, width: name_w, height: form.px(CONTROL) });
            if row.held.is_some() || !row.name.value.is_empty() || !row.value.value.is_empty() {
                let x = if over { x + name_w } else { value_x + value_w + tick_w };
                form.push(Part::Cross(Spot::Unset(at)), Rect { x: x + form.px(4.), y, width: form.px(28.), height: form.px(CONTROL) });
            }
            if over {
                y += form.px(CONTROL + 4.);
            }
            form.push(Part::Field(Control::EnvValue(field), if row.held.is_some() && row.hidden && !row.shown { String::new() } else { "value".into() }), Rect { x: value_x, y, width: value_w, height: form.px(CONTROL) });
            if row.held.is_some() && row.hidden {
                let eye = Rect { x: value_x + value_w - form.px(30.), y: y + form.px(2.), width: form.px(26.), height: form.px(24.) };
                form.push(Part::Eye(at, row.shown), eye);
            }
            if hides && row.held.is_some() {
                form.push(Part::Check(Spot::Hide(at), row.hidden, "Hidden".into()), Rect { x: value_x + value_w + form.px(10.), y, width: tick_w - form.px(10.), height: form.px(CONTROL) });
            }
            let key = format!("var:{at}");
            if let Some(Part::Saved) = self.state_of(&key) {
                let sw = card::saved_wide(form.scale);
                form.push(Part::Saved, Rect { x: value_x + value_w - sw - form.px(if row.hidden { 36. } else { 8. }), y, width: sw, height: form.px(CONTROL) });
            }
            form.y = y + form.px(CONTROL + if over { 12. } else { 6. });
            if self.env_removing == Some(at) {
                form.push(Part::Words("Remove this key? Press × again.".into(), Ink::Secondary, Style::Note), Rect { x: value_x, y: form.y, width: value_w, height: form.px(16.) });
                form.y += form.px(18.);
            }
            if let Some((refused, why)) = &self.refused
                && *refused == key
            {
                form.push(Part::Words(why.clone(), Ink::Blocked, Style::Note), Rect { x, y: form.y, width: w, height: form.px(16.) });
                form.y += form.px(18.);
            }
        }
        if let Some((refused, why)) = &self.refused
            && refused == "var:paste"
        {
            form.words(why, Ink::Blocked, Style::Note, 2);
        }
        if self.under_way("var:paste") {
            form.words("Keeping what was pasted…", Ink::Tertiary, Style::Note, 1);
        }
        form.y += form.px(4.);
        let mut next = form.x;
        form.flow(&mut next, Spot::Act(Act::AddVariable), "+ Add Variable", Look::Plain);
        if self.section().is_some_and(|section| section.here && !section.connection.remote()) || cfg!(test) {
            form.flow(&mut next, Spot::Act(Act::ImportEnv), "Import .env…", Look::Plain);
        }
        form.y += form.px(CONTROL + 8.);
        let hidden = if hides { "Hidden ones show as dots until their eye, here and on every other screen; one that looks like a key is hidden until you untick it." } else { "A value that looks like a key is shown as dots until its eye." };
        form.words(&format!("{hidden} Where a profile sets the same name, the profile’s value wins. Paste NAME=value lines into a name to add them all."), Ink::Secondary, Style::Note, 3);
        self.ports_parts(form);
    }

    /// Whether each workspace has ports of its own, under the variables, one
    /// of which may say `PORT` itself.
    fn ports_parts(&self, form: &mut Form) {
        let Some((section, told)) = self.section().and_then(|section| Some((section, section.told.get(self.root()?)?))) else { return };
        form.caption("Ports");
        let Some(on) = told.ports else {
            let name = if section.connection.name() == "local" { "this computer" } else { section.connection.name() };
            return form.words(&format!("Update Moonship on {name} to give each workspace ports of its own."), Ink::Secondary, Style::Note, 2);
        };
        let r = Rect { x: form.x, y: form.y, width: (wide(Style::Quiet, PORTS, form.scale) + form.px(34.)).min(form.w), height: form.px(CONTROL) };
        form.push(Part::Check(Spot::Switch("ports"), on, PORTS.into()), r);
        if let Some(state) = self.state_of("ports") {
            form.push(state, Rect { x: r.x + r.width + form.px(10.), width: card::saved_wide(form.scale), ..r });
        }
        form.y += form.px(CONTROL + 2.);
        form.words("Ten for each, the first as PORT and MOONSHIP_PORT. A PORT set here wins. The project’s own folder gets none: 3000 and 5173 stay there.", Ink::Secondary, Style::Note, 3);
        if let Some((_, why)) = self.refused.as_ref().filter(|(key, _)| key == "ports") {
            form.words(why, Ink::Blocked, Style::Note, 2);
        }
    }

    fn add_parts(&self, section: &Section, form: &mut Form) {
        let all = section.all.clone().unwrap_or_default();
        let place = all.place().to_owned();
        self.head(form, Part::Tile(None, "+".into()), "Add Project", &format!("A folder, a repository to clone, or a new project, on {}.", section.place()), None);
        let ground = Rect { x: form.x, y: form.y, width: form.px(330.).min(form.w), height: form.px(CONTROL) };
        let (folder, address) = (self.adding.folder, self.adding.address && !self.adding.folder);
        self.choices(form, ground, &[(Spot::Mode(0), "Folder", folder), (Spot::Mode(1), "Clone", address), (Spot::Mode(2), "New", !folder && !address)]);
        form.y += form.px(CONTROL + 18.);
        if folder {
            form.words(&format!("A folder on {} that holds a project, or will. It is added as it is: nothing in it is changed.", section.place()), Ink::Secondary, Style::Message, 3);
            form.y += form.px(8.);
            let y = form.y;
            form.button(Spot::Act(Act::OpenFolder), "Choose Folder…", Look::Primary, form.x, y);
            form.y += form.px(CONTROL + 12.);
        } else if address {
            // The clones first: what a person waits for after Clone.
            if !section.clones.is_empty() {
                form.caption("Clones");
                for clone in &section.clones {
                    self.clone_parts(form, clone);
                }
                form.caption("Another Repository");
            }
            let typed = self.fields.get(&Control::Address).is_some_and(|field| !field.value.trim().is_empty());
            let line = match (self.clone_target(), &self.refused) {
                (_, Some((key, why))) if key == "clone" => (why.clone(), Ink::Blocked),
                (Some(Ok(target)), _) => (format!("It goes to {target}."), Ink::Secondary),
                // A word alone is a search of the repositories below.
                (Some(Err(_)), _) if matches!(&section.repositories, Some(Ok(list)) if !list.is_empty()) && !self.fields.get(&Control::Address).is_some_and(|field| field.value.contains(['/', ':'])) => ("Choose one of your repositories below, or type owner/name.".into(), Ink::Secondary),
                (Some(Err(why)), _) => (why, Ink::Blocked),
                (None, _) => ("HTTPS or SSH, as git clone takes it. A GitHub repository can go by owner/name.".into(), Ink::Secondary),
            };
            let r = form.row("Address", FIELD + 80., CONTROL, Some(line));
            form.push(Part::Field(Control::Address, "owner/name, or the address git clone takes".into()), r);
            if let Some(paste) = self.adding.paste.as_ref().filter(|_| !typed) {
                let (cx, _) = form.column();
                let words = format!("Paste {paste}");
                let y = form.y - form.px(6.);
                form.button(Spot::Act(Act::Paste), &words, Look::Quiet, cx - form.px(8.), y);
                form.y += form.px(CONTROL + 6.);
            }
            match &section.repositories {
                Some(Ok(repositories)) if !repositories.is_empty() => {
                    let typed = self.fields.get(&Control::Address).map(|field| field.value.trim().to_owned()).unwrap_or_default();
                    let found: Vec<_> = repositories.iter().filter(|repo| crate::letters::has(&repo.name, &typed)).take(5).collect();
                    let (cx, cw) = form.column();
                    if !found.is_empty() && !repositories.iter().any(|repo| repo.name.eq_ignore_ascii_case(&typed)) {
                        form.push(Part::Column(if typed.is_empty() { "Your repositories, last pushed first".into() } else { "Your repositories".into() }), Rect { x: cx, y: form.y - form.px(4.), width: cw, height: form.px(14.) });
                        form.y += form.px(14.);
                        for repo in found {
                            form.push(Part::Repo(repo.name.clone(), repo.private, repo.about.clone()), Rect { x: cx - form.px(8.), y: form.y, width: cw.min(form.px(FIELD + 96.)), height: form.px(34.) });
                            form.y += form.px(34.);
                        }
                        form.y += form.px(12.);
                    }
                }
                Some(Err(_)) => {
                    let (cx, cw) = form.column();
                    form.y -= form.px(6.);
                    for line in lines_of("Sign in with gh auth login to find your GitHub repositories as you type.", Style::Note, cw, form.most(1), form.scale) {
                        form.push(Part::Words(line, Ink::Tertiary, Style::Note), Rect { x: cx, y: form.y, width: cw, height: form.px(16.) });
                        form.y += form.px(16.);
                    }
                    form.y += form.px(6.);
                }
                _ => {}
            }
            let r = form.row("Clone into", FIELD, CONTROL, Some(("Where projects go, as All Projects say.".into(), Ink::Secondary)));
            form.push(Part::Field(Control::CloneInto, place.clone()), r);
            let by_owner = self.adding.by_owner.unwrap_or(all.by_owner);
            let r = form.row("Folder per owner", 34., 20., Some(("As ghq lays them out: host/owner/name.".into(), Ink::Secondary)));
            form.push(Part::Switch(Spot::Switch("add:by-owner"), by_owner), r);
            let (cx, _) = form.column();
            let y = form.y;
            let b = form.button(Spot::Act(Act::Clone), "Clone", Look::Primary, cx, y);
            if self.under_way("clone") {
                form.push(Part::Spinner, Rect { x: b.x + b.width + form.px(8.), width: form.px(16.), ..b });
            }
            form.y += form.px(CONTROL + 8.);
        } else {
            let line = match self.new_target() {
                Some(target) => format!("It is made at {target}, with Git and an empty first commit."),
                None => "Its folder is named after it.".into(),
            };
            let r = form.row("Name", FIELD, CONTROL, self.says("make", line));
            form.push(Part::Field(Control::NewName, "lantern".into()), r);
            let r = form.row("In", FIELD, CONTROL, Some(("Where projects go, as All Projects say.".into(), Ink::Secondary)));
            form.push(Part::Field(Control::NewIn, place), r);
            let (_, cw) = form.column();
            // Seven, on further lines where they have no room on one.
            let fit = usize::try_from(cw / form.px(62.)).unwrap_or(1).clamp(1, IGNORES.len());
            let lines = IGNORES.len().div_ceil(fit);
            let a_line = IGNORES.len().div_ceil(lines);
            let r = form.row(".gitignore", (a_line as f64 * 70.).min(f64::from(cw) / form.scale), lines as f64 * (CONTROL + 4.) - 4., Some(("What Git leaves out of commits. General is what every project has, as .DS_Store and .env.".into(), Ink::Secondary)));
            let ignores: Vec<(Spot, &str, bool)> = IGNORES.iter().map(|(word, words)| (Spot::Ignore(word), *words, self.adding.ignore == *word)).collect();
            for (at, some) in ignores.chunks(a_line).enumerate() {
                let line = Rect { y: r.y + at as i32 * form.px(CONTROL + 4.), width: r.width * some.len() as i32 / a_line as i32, height: form.px(CONTROL), ..r };
                self.choices(form, line, some);
            }
            let gh = matches!(section.repositories, Some(Ok(_)));
            let line = if gh { "Makes its repository on GitHub with gh, and pushes the first commit." } else { "Sign in with gh auth login to make its repository on GitHub too." };
            let r = form.row("Make on GitHub", 34., 20., Some((line.into(), Ink::Secondary)));
            form.push(Part::Switch(Spot::Switch("add:github"), self.adding.github && gh), r);
            if self.adding.github && gh {
                let r = form.row("Visible to", 200., CONTROL, Some(("Private unless you choose Public.".into(), Ink::Secondary)));
                self.choices(form, r, &[(Spot::Private(true), "Private", self.adding.private), (Spot::Private(false), "Public", !self.adding.private)]);
            }
            let (cx, _) = form.column();
            let y = form.y;
            let b = form.button(Spot::Act(Act::Make), "Make Project", Look::Primary, cx, y);
            if self.under_way("make") {
                form.push(Part::Spinner, Rect { x: b.x + b.width + form.px(8.), width: form.px(16.), ..b });
            }
            form.y += form.px(CONTROL + 12.);
            if let Some((folder, said)) = &self.adding.made {
                form.words(said, Ink::Done, Style::Message, 4);
                let y = form.y;
                form.button(Spot::Act(Act::Show(folder.clone())), "Show Project", Look::Plain, form.x, y);
                form.y += form.px(CONTROL + 8.);
            }
        }
    }

    /// A clone: how far it is, or how it ended, and what can be done.
    fn clone_parts(&self, form: &mut Form, clone: &super::Cloning) {
        form.words(&clone.address, Ink::Label, Style::Quiet, 1);
        form.y -= form.px(4.);
        let y = form.y;
        match clone.state.as_str() {
            "running" => {
                let stop_w = wide(Style::Entry, "Stop", form.scale) + form.px(24.);
                let meter = Rect { x: form.x, y: y + form.px(11.), width: (form.w - stop_w - form.px(16.)).max(0), height: form.px(6.) };
                form.push(Part::Meter(clone.percent), meter);
                form.push(Part::Button(Spot::Act(Act::Stop(clone.id.clone())), "Stop".into(), Look::Plain), Rect { x: form.x + form.w - stop_w, y, width: stop_w, height: form.px(CONTROL) });
                form.y += form.px(CONTROL + 2.);
                let stage = match clone.stage.as_str() {
                    "connecting" => "Reaching the repository…".to_owned(),
                    "receiving" => "Receiving objects".to_owned(),
                    "resolving" => "Resolving deltas".to_owned(),
                    "counting" => "Counting objects".to_owned(),
                    "compressing" => "Compressing objects".to_owned(),
                    "checkout" | "updating" => "Writing the files".to_owned(),
                    other => other.to_owned(),
                };
                let percent = if clone.percent >= 0 { format!("  {}%", clone.percent) } else { String::new() };
                let detail = if clone.detail.is_empty() { String::new() } else { format!("  ·  {}", clone.detail) };
                form.words(&format!("{stage}{percent}{detail}  ·  into {}", clone.shown), Ink::Secondary, Style::Note, 2);
            }
            "done" => {
                form.words(&format!("Cloned into {}.", clone.shown), Ink::Done, Style::Message, 2);
                let mut next = form.x;
                form.flow(&mut next, Spot::Act(Act::Show(clone.folder.clone())), "Show Project", Look::Plain);
                form.flow(&mut next, Spot::Act(Act::Dismiss(clone.id.clone())), "Dismiss", Look::Quiet);
                form.y += form.px(CONTROL + 6.);
            }
            "failed" => {
                // The reason first, in plain words; each its own step; Git's
                // words folded under Details (0.31).
                let failure = Failure::read(&clone.said, &clone.address);
                form.words(failure.reason, Ink::Blocked, Style::Quiet, 2);
                form.words(failure.line, Ink::Secondary, Style::Message, 3);
                if let Some(kept) = &failure.kept {
                    form.words(kept, Ink::Secondary, Style::Note, 2);
                }
                let mut next = form.x;
                form.flow(&mut next, Spot::Act(Act::EditAddress(clone.id.clone())), "Edit Address", Look::Plain);
                form.flow(&mut next, Spot::Act(Act::TryAgain(clone.id.clone())), "Try Again", Look::Plain);
                let here = self.section().is_some_and(|section| section.here);
                if failure.sign_in && here {
                    form.flow(&mut next, Spot::Act(Act::SignIn), "Sign In to GitHub…", Look::Plain);
                }
                self.reveal_button(form, clone, &mut next);
                form.flow(&mut next, Spot::Act(Act::Dismiss(clone.id.clone())), "Dismiss", Look::Quiet);
                form.y += form.px(CONTROL + 8.);
                if failure.sign_in && !here {
                    let on = self.section().map_or(String::new(), |section| section.title.clone());
                    form.words(&format!("Sign in on {on}: run gh auth login --hostname github.com there."), Ink::Secondary, Style::Note, 2);
                }
                if !failure.git.is_empty() {
                    let open = self.details.contains(&clone.id);
                    let y = form.y;
                    let words = if open { "▾ Details (what Git said)" } else { "▸ Details (what Git said)" };
                    form.button(Spot::Act(Act::Details(clone.id.clone())), words, Look::Quiet, form.x - form.px(8.), y);
                    form.y += form.px(CONTROL + 2.);
                    if open {
                        for line in failure.git.lines().take(12) {
                            form.words(line, Ink::Secondary, Style::Code, 8);
                            form.y -= form.px(6.);
                        }
                        form.y += form.px(6.);
                    }
                }
            }
            _ => {
                let said = if clone.left && !clone.said.is_empty() { clone.said.as_str() } else { "Stopped. Nothing of it was kept." };
                form.words(said, Ink::Tertiary, Style::Message, 3);
                let mut next = form.x;
                self.reveal_button(form, clone, &mut next);
                form.flow(&mut next, Spot::Act(Act::Dismiss(clone.id.clone())), "Dismiss", Look::Quiet);
                form.y += form.px(CONTROL + 6.);
            }
        }
        form.y += form.px(10.);
    }

    /// Show in Finder, or in the file manager, for the folder a clone left
    /// on this computer, in the row of its buttons.
    fn reveal_button(&self, form: &mut Form, clone: &super::Cloning, next: &mut i32) {
        let here = self.section().is_some_and(|section| !section.connection.remote());
        if clone.left && here {
            let label = if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" };
            form.flow(next, Spot::Act(Act::Reveal(clone.folder.clone())), label, Look::Plain);
        }
    }

    fn cleanup_parts(&self, section: &Section, of: Option<&str>, form: &mut Form) {
        let name = of.map(|root| section.listed(root).map_or_else(|| seam_name(root).to_owned(), |p| p.name.clone()));
        let line = match &name {
            Some(name) => format!("The workspaces of {name}."),
            None => format!("The workspaces of every project on {}.", section.place()),
        };
        let tile = match of.and_then(|root| section.listed(root)) {
            Some(listed) => Part::Tile(Some(listed.hue), listed.letters.clone()),
            None => Part::Tile(None, "branches".into()),
        };
        self.head(form, tile, "Clean Up Workspaces", &line, Some((Spot::Act(Act::LookAgain), "Refresh", Look::Plain)));
        let Some(cleanup) = &section.cleanup else {
            form.words("Looking at each workspace: what it holds, when it last changed, and whether its branch is merged…", Ink::Tertiary, Style::Message, 2);
            return;
        };
        let cleanup = match cleanup {
            Ok(cleanup) => cleanup,
            Err(why) => {
                form.words(why, Ink::Blocked, Style::Message, 3);
                return;
            }
        };
        let proposed: Vec<&super::Gone> = cleanup.items.iter().filter(|gone| !gone.why.is_empty()).collect();
        let others: Vec<&super::Gone> = cleanup.items.iter().filter(|gone| gone.why.is_empty()).collect();
        let count = match proposed.len() {
            0 => "No workspace can go now.".to_owned(),
            1 => "1 workspace can go.".to_owned(),
            n => format!("{n} workspaces can go."),
        };
        form.words(&count, Ink::Label, Style::Task, 1);
        form.words("Merged ones and those untouched for long are proposed. One that holds work found nowhere else is not ticked. Ticked, it goes as Delete… takes any workspace: files not committed go to Git’s stash, and a branch with commits found nowhere else stays.", Ink::Secondary, Style::Message, 3);
        for gone in &proposed {
            self.gone_parts(form, gone, of.is_none(), section, cleanup.now);
        }
        if !others.is_empty() {
            form.caption("The Others");
            for gone in &others {
                self.gone_parts(form, gone, of.is_none(), section, cleanup.now);
            }
        }
        if let Some((at, names)) = &cleanup.last
            && !names.is_empty()
        {
            form.y += form.px(8.);
            form.words(&format!("Deleted by themselves {}: {}.", when(*at, cleanup.now), names.join(", ")), Ink::Tertiary, Style::Note, 3);
        }
    }

    /// A workspace of the cleanup: its tick, name, why, size, and what it
    /// holds.
    fn gone_parts(&self, form: &mut Form, gone: &super::Gone, all: bool, section: &Section, now: u64) {
        let y = form.y;
        let can = !gone.key.is_empty() && self.deleting.is_none();
        let on = self.ticks.contains(&gone.id);
        let tick = form.px(20.);
        let row_x = form.x + tick + form.px(12.);
        let size_w = form.px(90.);
        let room = (form.x + form.w - size_w - row_x).max(0);
        form.push(Part::Tick(gone.id.clone(), on, can), Rect { x: form.x, y: y + form.px(1.), width: tick, height: tick });
        let project = if all { section.listed(&gone.root).map_or_else(|| seam_name(&gone.root).to_owned(), |p| p.name.clone()) } else { String::new() };
        let title = if project.is_empty() { gone.name.clone() } else { format!("{}  ·  {project}", gone.name) };
        form.push(Part::Words(title, Ink::Label, Style::Quiet), Rect { x: row_x, y, width: room, height: form.px(22.) });
        form.push(Part::Words(if gone.bytes == 0 && !gone.more { String::new() } else { size(gone.bytes, gone.more) }, Ink::Secondary, Style::Figure), Rect { x: form.x + form.w - size_w, y, width: size_w, height: form.px(22.) });
        let mut lines: Vec<(String, Ink)> = Vec::new();
        let changed = if gone.touched == 0 { String::new() } else { format!("changed {}", when(gone.touched, now)) };
        let why = if gone.why.is_empty() { changed.clone() } else if gone.why.starts_with("Merged") && !changed.is_empty() { format!("{}, {changed}", gone.why) } else { gone.why.clone() };
        let branch = if gone.branch.is_empty() { String::new() } else { format!("  ·  {}", gone.branch) };
        let mut first = format!("{why}{branch}");
        if let Some(first_char) = first.get(..1) {
            first = first_char.to_uppercase() + &first[1..];
        }
        lines.push((first, Ink::Secondary));
        if !gone.problem.is_empty() {
            lines.push((gone.problem.clone(), Ink::Blocked));
        }
        if !gone.holds.is_empty() {
            lines.push((format!("Holds {}.", gone.holds), Ink::Blocked));
            // Ticked, what Delete does with each, as ADR 0014 has it.
            if on {
                let many = |n: u64, one: &str, more: &str| if n == 1 { one.to_owned() } else { more.replace('#', &n.to_string()) };
                if gone.uncommitted > 0 {
                    lines.push((many(gone.uncommitted, "Delete puts the uncommitted file in Git’s stash, under the workspace’s name.", "Delete puts the # uncommitted files in Git’s stash, under the workspace’s name."), Ink::Secondary));
                }
                if gone.commits > 0 {
                    // Of several repositories some may keep it and some not.
                    let (one, more) = if section.works.contains(&gone.id) {
                        ("Its branch stays in the repository with the commit found only there.", "Its branch stays in each repository with commits found only there, # in all.")
                    } else {
                        ("Its branch stays, with the commit found only there.", "Its branch stays, with the # commits found only there.")
                    };
                    lines.push((many(gone.commits, one, more), Ink::Secondary));
                }
                if gone.lost > 0 {
                    lines.push((many(gone.lost, "1 ignored file found only there is lost.", "# ignored files found only there are lost."), Ink::Blocked));
                }
            }
        }
        if gone.terminals > 0 {
            lines.push((if gone.terminals == 1 { "1 Terminal open in it: Delete closes it.".into() } else { format!("{} Terminals open in it: Delete closes them.", gone.terminals) }, Ink::Secondary));
        }
        if gone.fate == "kept" {
            lines.push(("Its folder stays: Moonship did not make it. Only its row goes.".into(), Ink::Secondary));
        }
        if let Some(why) = self.deleted.get(&gone.id) {
            lines.push((why.clone(), Ink::Blocked));
        }
        let mut ly = y + form.px(22.);
        for (line, ink) in lines {
            for part in lines_of(&line, Style::Note, room + size_w, form.most(2), form.scale) {
                form.push(Part::Words(part, ink, Style::Note), Rect { x: row_x, y: ly, width: room + size_w, height: form.px(16.) });
                ly += form.px(16.);
            }
        }
        form.y = ly + form.px(12.);
    }

    /// The foot of the cleanup: what is ticked, and Delete.
    fn cleanup_foot(&self, section: &Section, r: Rect, scale: f64) -> Vec<(Part, Rect)> {
        let px = |n: f64| (n * scale).round() as i32;
        let Some(Ok(cleanup)) = &section.cleanup else { return Vec::new() };
        let ticked: Vec<&super::Gone> = cleanup.items.iter().filter(|gone| self.ticks.contains(&gone.id) && !gone.key.is_empty()).collect();
        let mut foot = vec![(Part::Rule, Rect { x: r.x - px(28.), y: r.y, width: r.width + px(56.), height: px(1.).max(1) })];
        let mid = r.y + (r.height - px(CONTROL)) / 2;
        let (words, look) = match &self.deleting {
            Some(super::Deleting { done, all, .. }) => (format!("Deleting {} of {all}…", (done + 1).min(*all)), Look::Quiet),
            None if ticked.is_empty() => ("Delete".to_owned(), Look::Plain),
            None if ticked.len() == 1 => ("Delete 1 Workspace".to_owned(), Look::Danger),
            None => (format!("Delete {} Workspaces", ticked.len()), Look::Danger),
        };
        let bw = wide(Style::Tab, &words, scale) + px(28.);
        let b = Rect { x: r.x + r.width - bw, y: mid, width: bw, height: px(CONTROL) };
        let bytes: u64 = ticked.iter().map(|gone| gone.bytes).sum();
        let more = ticked.iter().any(|gone| gone.more);
        let said = match ticked.len() {
            0 => "Tick what is to go.".to_owned(),
            n => format!("{n} ticked: {} on disk.", size(bytes, more)),
        };
        foot.push((Part::Words(said, Ink::Secondary, Style::Message), Rect { x: r.x, y: mid, width: (b.x - r.x - px(12.)).max(0), height: px(CONTROL) }));
        foot.push((Part::Button(Spot::Act(Act::Delete), words, look), b));
        foot
    }

    /// The controls Tab goes through, in order.
    fn controls(&self, layout: &Layout) -> Vec<Spot> {
        layout.spots().into_iter().map(|(spot, _)| spot).filter(|spot| !matches!(spot, Spot::Row(_) | Spot::Tab(_))).collect()
    }

    /// Keeps what the field with the keys says, unless the keys go to `to`
    /// in the same row being typed.
    pub(super) fn leave(&mut self, to: Option<&Spot>, waker: &Waker) {
        let Some(Spot::Field(control)) = self.focus.clone() else { return };
        if let (Control::EnvName(a), Some(Spot::Field(Control::EnvValue(b)))) = (control, to)
            && a == *b
            && self.env.get(usize::from(a)).is_some_and(|row| row.held.is_none())
        {
            return;
        }
        // A field of a form is the form's: nothing is kept by leaving it.
        self.keep(control, waker);
    }

    /// The field with the keys put back to what its computer holds.
    fn restore(&mut self, control: Control, waker: &Waker) {
        match control {
            Control::EnvName(at) | Control::EnvValue(at) => {
                let at = usize::from(at);
                let told = self.root().and_then(|root| self.section()?.told.get(root)).map(|told| told.variables.clone()).unwrap_or_default();
                let mut open = false;
                if let Some(row) = self.env.get_mut(at) {
                    match &row.held {
                        Some(held) if matches!(control, Control::EnvName(_)) => row.name = TextField::new(held.clone(), false),
                        // One that was not told is dotted again, and read
                        // anew where its eye is open.
                        Some(held) => {
                            let value = told.into_iter().find(|(name, _)| name == held).and_then(|(_, value)| value);
                            row.value = TextField::new(value.unwrap_or_default(), false);
                            open = std::mem::take(&mut row.shown);
                        }
                        None => *row = Var::default(),
                    }
                }
                if open {
                    self.press_eye(at, waker);
                }
            }
            _ => {
                if let Some(filled) = self.filled.get(&control).cloned() {
                    self.fields.insert(control, TextField::new(filled, false));
                }
            }
        }
        if self.refused.as_ref().is_some_and(|(key, _)| key.starts_with("field:") || key.starts_with("var:")) {
            self.refused = None;
        }
    }

    pub(super) fn field_of(&mut self, control: Control) -> Option<&mut TextField> {
        match control {
            Control::EnvName(at) => self.env.get_mut(usize::from(at)).map(|row| &mut row.name),
            Control::EnvValue(at) => self.env.get_mut(usize::from(at)).map(|row| &mut row.value),
            _ => Some(self.fields.entry(control).or_default()),
        }
    }

    fn field_ref(&self, control: Control) -> Option<&TextField> {
        match control {
            Control::EnvName(at) => self.env.get(usize::from(at)).map(|row| &row.name),
            Control::EnvValue(at) => self.env.get(usize::from(at)).map(|row| &row.value),
            _ => self.fields.get(&control),
        }
    }

    /// What was typed in a field: a refusal of it goes, and the empty row
    /// of the variables, typed in, gets another after it.
    fn typed(&mut self, control: Control) {
        if self.refused.as_ref().is_some_and(|(key, _)| *key == super::key_of(control) || key.starts_with("var:") || key == "clone" || key == "make") {
            self.refused = None;
        }
        if let Control::EnvName(at) | Control::EnvValue(at) = control
            && usize::from(at) + 1 == self.env.len()
            && self.env.last().is_some_and(|row| row.held.is_none() && (!row.name.value.is_empty() || !row.value.value.is_empty()))
        {
            self.env.push(Var::default());
        }
        if control == Control::Address {
            (self.adding.paste, self.adding.asked) = (None, None);
        }
    }

    /// What the clipboard holds, where Add Project asked for it: an address
    /// of a repository is offered. Whether it was asked here.
    pub fn pasteboard_told(&mut self, asked: usize, text: &str) -> bool {
        if self.adding.asked != Some(asked) {
            return false;
        }
        self.adding.asked = None;
        if let Some(address) = pasted_address(text) {
            self.adding.paste = Some(address);
        }
        true
    }

    fn press(&mut self, spot: Spot, layout: &Layout, waker: &Waker) -> Outcome {
        match spot {
            Spot::Tab(at) => self.go_to_tab(at, waker),
            Spot::Row(pick) => self.choose(pick, waker),
            Spot::AddRow => self.choose(Pick::Add, waker),
            Spot::PageMore => return Outcome::Folded(layout.rect(&Spot::PageMore).unwrap_or_default(), vec![("Add Project".into(), "add")]),
            Spot::Show(at) => self.show_tab(at, waker),
            Spot::MoreTabs => return Outcome::Folded(layout.rect(&Spot::MoreTabs).unwrap_or_default(), self.folded_tabs(layout)),
            Spot::Archived => self.show_archived = !self.show_archived,
            Spot::Field(control) => self.focus = Some(Spot::Field(control)),
            Spot::Color(hue) => {
                if let Some(root) = self.root().map(str::to_owned) {
                    let color = hue.and_then(|hue| crate::projects::settings::COLORS.get(hue)).copied().unwrap_or_default();
                    self.change(Some(root), "color", vec![color.into()], "color".into(), waker);
                }
            }
            Spot::Share(at, path, how) => {
                if let Some(whose) = self.nth_of(at).and_then(|one| self.whose(&one.folder)) {
                    let key = self.key_in(&format!("share:{path}"), &whose.folder);
                    self.change_of(Some(whose), "share", vec![path, how.into()], key, waker);
                }
            }
            Spot::Switch(key) => {
                // Without gh signed in, no repository can be made.
                if key == "add:github" && !matches!(self.section().and_then(|section| section.repositories.as_ref()), Some(Ok(_))) {
                    return Outcome::Stay;
                }
                self.flip(key, waker);
            }
            Spot::Follow(key) => self.follow(key, waker),
            Spot::Start(at) => return self.nth_of(at).map_or(Outcome::Stay, |one| Outcome::Start(layout.rect(&Spot::Start(at)).unwrap_or_default(), one.folder)),
            Spot::TakeOut(folder) => return self.take_out(folder),
            Spot::Act(Act::AddRepository(folder)) => {
                let Some(root) = self.root().map(str::to_owned) else { return Outcome::Stay };
                return match folder {
                    Some(folder) => Outcome::AddRepository(root, folder),
                    None => Outcome::OfferRepositories(root, layout.rect(&Spot::Act(Act::AddRepository(None))).unwrap_or_default()),
                };
            }
            Spot::Default(key) => return Outcome::Default(layout.rect(&Spot::Default(key)).unwrap_or_default(), key, self.root().map(str::to_owned)),
            Spot::ResetDefault(key) => return self.root().map_or(Outcome::Stay, |root| Outcome::ResetDefault(key, root.to_owned())),
            Spot::Eye(at) => self.press_eye(at, waker),
            Spot::Unset(at) => self.unset(at, waker),
            Spot::Tick(id) => {
                if self.deleting.is_none() && !self.ticks.remove(&id) {
                    self.ticks.insert(id);
                }
            }
            Spot::Repo(name) => {
                self.fields.insert(Control::Address, TextField::new(name, false));
                (self.adding.paste, self.adding.asked) = (None, None);
                self.refused = None;
                self.focus = Some(Spot::Act(Act::Clone));
            }
            Spot::Mode(way) => {
                (self.adding.folder, self.adding.address) = (way == 0, way == 1);
                self.refused = None;
                self.focus = match way {
                    0 => Some(Spot::Act(Act::OpenFolder)),
                    1 => Some(Spot::Field(Control::Address)),
                    _ => Some(Spot::Field(Control::NewName)),
                };
            }
            Spot::Ignore(kind) => self.adding.ignore = kind,
            Spot::Private(private) => self.adding.private = private,
            Spot::PublishAs(private) => self.publishing = Some(private),
            Spot::Act(Act::More) => return Outcome::More(layout.rect(&Spot::Act(Act::More)).unwrap_or_default()),
            Spot::Act(act) => return self.act(act, waker),
            Spot::SetupOn(at) => self.setup_on(at, waker),
            Spot::Hide(at) => self.hide(at, waker),
        }
        Outcome::Stay
    }

    fn act(&mut self, act: Act, waker: &Waker) -> Outcome {
        let root = self.root().map(str::to_owned);
        match act {
            Act::Publish => self.publishing = Some(true),
            Act::PublishNow => {
                if let (Some(root), Some(private)) = (root, self.publishing) {
                    self.on_way.insert(self.of("publish"));
                    self.refused = None;
                    let visibility = if private { "private" } else { "public" };
                    self.ask(self.tab, super::Asked::Publish(root.clone()), super::words(&["publish", &root, visibility]), waker);
                }
            }
            Act::Cancel => {
                self.publishing = None;
                self.refused = None;
            }
            // Asked over the page, and done by the window.
            Act::Remove => {
                self.publishing = None;
                if let Some(root) = root {
                    return Outcome::Remove(self.tab, root);
                }
            }
            Act::Pin | Act::Archive => {
                let told = root.as_ref().and_then(|root| self.section()?.told.get(root));
                let (key, on) = match act {
                    Act::Pin => ("pinned", told.and_then(|told| told.pinned)),
                    _ => ("archived", told.and_then(|told| told.archived)),
                };
                if let (Some(root), Some(on)) = (root, on) {
                    self.change(Some(root), key, vec![if on { "off" } else { "on" }.into()], key.into(), waker);
                }
            }
            Act::UseFound => {
                let found = root.as_ref().and_then(|root| self.section().and_then(|section| section.about.get(root))).and_then(|about| about.as_ref().ok()).and_then(|about| about.found.clone());
                if let (Some(root), Some(found)) = (root, found) {
                    self.relocate(root, found, false, waker);
                }
            }
            Act::Relocate => {
                let typed = self.fields.get(&Control::Moved).map(|field| field.value.trim().to_owned()).unwrap_or_default();
                if let Some(root) = root {
                    match self.section().and_then(|section| section.folder(&typed)) {
                        Some(to) => self.relocate(root, to, false, waker),
                        None => self.refused = Some(("relocate".into(), "Type the folder from / or from ~, as ~/Developer/name.".into())),
                    }
                }
            }
            Act::RelocateAnyway => {
                if let (Some(root), Some((to, _))) = (root, self.differs.clone()) {
                    self.relocate(root, to, true, waker);
                }
            }
            Act::CleanUp => self.choose(Pick::Cleanup(root), waker),
            Act::CleanUpAll => self.choose(Pick::Cleanup(None), waker),
            Act::LookAgain => {
                if matches!(self.chosen, Pick::Cleanup(_)) {
                    self.note = None;
                    self.look_again(waker);
                } else {
                    self.look(waker, true);
                }
            }
            Act::Delete => return Outcome::DeleteTicked,
            Act::Clone => self.clone_now(waker),
            Act::Stop(id) => self.ask(self.tab, super::Asked::CloneDone, super::words(&["clone-stop", &id]), waker),
            Act::Dismiss(id) => {
                if let Some(section) = self.section_mut() {
                    section.clones.retain(|clone| clone.id != id);
                }
                self.ask(self.tab, super::Asked::CloneDone, super::words(&["clone-dismiss", &id]), waker);
            }
            Act::TryAgain(id) => self.clone_again(&id, waker),
            Act::Show(folder) => {
                // As the list has it: the folder made, where it is listed.
                let root = self.section().and_then(|section| section.projects.iter().find(|p| p.root == folder || std::path::Path::new(&folder).ends_with(seam_name(&p.root)) && p.root.ends_with(seam_name(&folder)))).map(|p| p.root.clone());
                self.choose(Pick::Project(root.unwrap_or(folder)), waker);
            }
            Act::Make => self.make_now(waker),
            Act::OpenFolder => return Outcome::OpenFolder,
            Act::Reveal(folder) => return Outcome::Reveal(folder),
            Act::Paste => {
                if let Some(paste) = self.adding.paste.take() {
                    self.fields.insert(Control::Address, TextField::new(paste, false));
                    self.focus = Some(Spot::Act(Act::Clone));
                }
            }
            Act::StopAllowing(at) => self.stop_allowing(at, waker),
            Act::EditAddress(id) => {
                let address = self.section().and_then(|section| section.clones.iter().find(|clone| clone.id == id)).map(|clone| clone.address.clone());
                if let Some(address) = address {
                    let mut field = TextField::new(address, false);
                    field.select_all();
                    self.fields.insert(Control::Address, field);
                    self.focus = Some(Spot::Field(Control::Address));
                    self.refused = None;
                    return self.act(Act::Dismiss(id), waker);
                }
            }
            Act::Details(id) => {
                if !self.details.remove(&id) {
                    self.details.insert(id);
                }
            }
            Act::SignIn => return Outcome::SignIn,
            Act::More => return Outcome::More(Rect::default()),
            Act::ResetStart(at) => {
                if let Some(one) = self.nth_of(at) {
                    self.set_start(self.tab, &one.folder, String::new(), waker);
                }
            }
            Act::ResetBranch => {
                if let Some(root) = root {
                    self.fields.insert(Control::Branch, TextField::new(String::new(), false));
                    self.filled.insert(Control::Branch, String::new());
                    self.change(Some(root), "branch", vec!["--follow".into()], super::key_of(Control::Branch), waker);
                }
            }
            Act::EditAction(id) => return self.actions_outcome(crate::app::actions::page::Chosen::Action(id)),
            Act::AddAction => return self.actions_outcome(crate::app::actions::page::Chosen::New),
            Act::AddFound => self.add_found(waker),
            Act::ImportEnv => return Outcome::ImportEnv,
            Act::AddVariable => {
                if let Some(last) = self.env.len().checked_sub(1) {
                    self.focus = Some(Spot::Field(Control::EnvName(super::field_at(last))));
                }
            }
            Act::WhatRuns(at) => self.what_runs = if self.what_runs == Some(at) { None } else { Some(at) },
            // Done by the window: `press`.
            Act::AddRepository(_) => {}
        }
        Outcome::Stay
    }

    /// The project at `root` of a computer is on its way out of Moonship, or
    /// no more: the window takes it out.
    pub fn leaves(&mut self, computer: &str, root: &str, on_way: bool) {
        let Some(at) = self.sections.iter().position(|section| section.computer == computer) else { return };
        let of = (at, Some(root.to_owned()), "remove".to_owned());
        if on_way {
            self.on_way.insert(of);
        } else {
            self.on_way.remove(&of);
        }
    }

    /// It left: the page lets go of it, and says so where it showed it.
    pub fn left(&mut self, computer: &str, root: &str) {
        self.leaves(computer, root, false);
        let Some(at) = self.sections.iter().position(|section| section.computer == computer) else { return };
        let name = self.called(at, root);
        let section = &mut self.sections[at];
        section.projects.retain(|p| p.root != root);
        section.told.remove(root);
        section.about.remove(root);
        if at == self.tab && self.root() == Some(root) {
            self.chosen = Pick::All;
            self.note = Some((format!("{name} is no longer in Moonship. Its files are where they were."), Ink::Done));
        }
    }

    /// How the head's and the tabs' parts are lit: by the pointer, or by
    /// the keys.
    fn lit_of(&self, pairs: &[(Spot, page::Part)]) -> page::Lit {
        let of = |spot: &Option<Spot>| spot.as_ref().and_then(|spot| pairs.iter().find(|(s, _)| s == spot).map(|&(_, part)| part));
        page::Lit { hover: of(&self.hover), pressed: None, keys: of(&self.focus) }
    }

    fn relocate(&mut self, root: String, to: String, anyway: bool, waker: &Waker) {
        self.on_way.insert(self.of("relocate"));
        self.refused = None;
        self.differs = None;
        let mut words = vec!["relocate", root.as_str(), to.as_str()];
        if anyway {
            words.push("--anyway");
        }
        self.ask(self.tab, super::Asked::Relocate(root.clone(), to.clone()), super::words(&words), waker);
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        let outcome = self.take_event(view, event, size, scale);
        if matches!(event, Event::Key(_)) || matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Down) {
            self.show_focus(size, scale);
        }
        outcome
    }

    /// Scrolls the detail so that what has the keys is in its view.
    fn show_focus(&mut self, size: (usize, usize), scale: f64) {
        let Some(spot) = self.focus.clone() else { return };
        let layout = self.lay_out(size, scale);
        let Some(r) = layout.parts.iter().find(|(part, _)| part.spot().as_ref() == Some(&spot)).map(|(_, r)| *r) else { return };
        let view = layout.detail_view;
        let pad = (24. * scale).round() as i32;
        let by = if r.y + r.height + pad > view.y + view.height {
            f64::from(r.y + r.height + pad - (view.y + view.height)) / scale
        } else if r.y - pad < view.y {
            -f64::from(view.y - (r.y - pad)) / scale
        } else {
            return;
        };
        let (_, end) = layout.ends(scale);
        self.detail_top = (self.detail_top.min(end) + by).clamp(0., end);
    }

    fn take_event(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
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
                    // Esc: a field first, then a question, then the page.
                    (0x35, _) => match field {
                        Some(control) => {
                            self.restore(control, &waker);
                            self.focus = None;
                        }
                        None if self.publishing.is_some() => self.publishing = None,
                        None if self.env_removing.is_some() => self.env_removing = None,
                        None if self.taking_out.is_some() => self.taking_out = None,
                        None => return Outcome::Close,
                    },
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
                            let to = controls[next].clone();
                            self.leave(Some(&to), &waker);
                            self.focus = Some(to);
                            if let Some(Spot::Field(control)) = self.focus
                                && let Some(field) = self.field_of(control)
                            {
                                field.select_all();
                            }
                        }
                    }
                    (0x24 | 0x4c, 0) => match field {
                        Some(Control::Address | Control::CloneInto) => self.clone_now(&waker),
                        Some(Control::NewName | Control::NewIn) => self.make_now(&waker),
                        Some(Control::Moved) => return self.act(Act::Relocate, &waker),
                        Some(Control::EnvName(at)) => {
                            let to = Spot::Field(Control::EnvValue(at));
                            self.leave(Some(&to), &waker);
                            self.focus = Some(to);
                        }
                        Some(control @ Control::EnvValue(at)) => {
                            if self.keep(control, &waker) {
                                let next = (usize::from(at) + 1).min(self.env.len().saturating_sub(1));
                                let next = if self.env.get(usize::from(at)).is_some_and(|row| row.held.is_none()) { usize::from(at) + 1 } else { next };
                                if next >= self.env.len() {
                                    self.env.push(Var::default());
                                }
                                self.focus = Some(Spot::Field(Control::EnvName(super::field_at(next))));
                            }
                        }
                        Some(control) => {
                            self.keep(control, &waker);
                            self.focus = None;
                        }
                        None => {
                            if let Some(spot) = self.focus.clone() {
                                return self.press(spot, &layout, &waker);
                            }
                        }
                    },
                    (0x31, 0) if field.is_none() => {
                        if let Some(spot) = self.focus.clone() {
                            return self.press(spot, &layout, &waker);
                        }
                    }
                    (0x7e | 0x7d, 0) if field.is_none() => {
                        let rows: Vec<Pick> = layout.rows.iter().map(|(pick, _)| pick.clone()).collect();
                        if !rows.is_empty() {
                            let at = rows.iter().position(|pick| *pick == self.chosen || matches!((&self.chosen, pick), (Pick::Cleanup(Some(root)), Pick::Project(other)) if root == other));
                            let to = match (at, key.code == 0x7d) {
                                (None, _) => 0,
                                (Some(at), true) => (at + 1).min(rows.len() - 1),
                                (Some(at), false) => at.saturating_sub(1),
                            };
                            self.choose(rows[to].clone(), &waker);
                            self.reveal(&layout, scale);
                        }
                    }
                    _ => {
                        if let Some(control) = field
                            && self.field_of(control).is_some_and(|text| text.edit_key(view, key))
                        {
                            self.typed(control);
                        }
                    }
                }
            }
            Event::Paste(words) if matches!(field, Some(Control::EnvName(_))) && self.paste_env(words, &waker) => {}
            Event::Paste(words) if matches!(field, Some(Control::EnvValue(_))) => {
                let control = field.unwrap_or(Control::Name);
                match self.field_of(control).map(|text| text.paste_value(words)) {
                    Some(Ok(true)) => self.typed(control),
                    Some(Err(why)) => {
                        if let Control::EnvValue(at) = control {
                            self.refused = Some((format!("var:{at}"), why.into()));
                        }
                    }
                    Some(Ok(false)) | None => {}
                }
            }
            Event::Text(words) | Event::Paste(words) if field.is_some() => {
                let control = field.unwrap_or(Control::Name);
                if self.field_of(control).is_some_and(|text| text.insert(words, matches!(event, Event::Paste(_)))) {
                    self.typed(control);
                }
            }
            Event::Marked { text, selected } if field.is_some() => {
                if let Some(field) = field.and_then(|control| self.field_of(control)) {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
            }
            Event::Copy => {
                if let Some(field) = field.and_then(|control| self.field_ref(control))
                    && let Some(words) = field.selected_text()
                {
                    let _ = view.set_pasteboard_text(words);
                }
            }
            Event::Scroll(scroll) => {
                let (x, y) = (scroll.x, scroll.y);
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                let (list, detail) = layout.ends(scale);
                if layout.rows_view.contains(x, y) {
                    self.list_top = (self.list_top.min(list) - by).clamp(0., list);
                } else if layout.detail_view.contains(x, y) {
                    self.detail_top = (self.detail_top.min(detail) - by).clamp(0., detail);
                }
                self.hover = None;
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let spot = layout.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match &spot {
                            Some(Spot::Field(_)) => Pointer::Text,
                            Some(spot) if spot.pressable() => Pointer::Link,
                            _ => Pointer::Arrow,
                        });
                        if spot != self.hover {
                            let tip = spot.as_ref().and_then(|spot| self.tip(spot).or_else(|| layout.tiles.then(|| self.tile_tip(spot, &layout)).flatten()));
                            view.tool_tip(tip.as_deref());
                        }
                        self.hover = spot;
                    }
                    MouseKind::Down if layout.page_head.unseen(mouse.x, mouse.y) => {}
                    MouseKind::Down if !layout.sheet.contains(mouse.x, mouse.y) && self.inside.is_some() => return Outcome::Stay,
                    MouseKind::Down if !layout.sheet.contains(mouse.x, mouse.y) => {
                        self.leave(None, &waker);
                        return Outcome::Close;
                    }
                    // A right press on a project's row: it is chosen as by a
                    // press, and what its "…" offers is where the pointer is.
                    MouseKind::Down if mouse.second() => {
                        if let Some(spot @ Spot::Row(Pick::Project(_))) = spot {
                            self.leave(Some(&spot), &waker);
                            self.press(spot, &layout, &waker);
                            return Outcome::More(Rect::default());
                        }
                    }
                    // No other button of the pointer presses anything here.
                    MouseKind::Down if mouse.button != 0 => {}
                    MouseKind::Down => match spot {
                        Some(Spot::Field(control)) => {
                            // As it is drawn while it is pressed.
                            let words = layout.rect(&Spot::Field(control)).map(|r| self.words_in(control, r, &layout, scale));
                            if field != Some(control) {
                                self.leave(Some(&Spot::Field(control)), &waker);
                            }
                            self.focus = Some(Spot::Field(control));
                            if let (Some(text), Some(words)) = (self.field_of(control), words) {
                                text.pointer_in(face(control), mouse, words, scale);
                            }
                        }
                        Some(spot) => {
                            self.leave(Some(&spot), &waker);
                            self.focus = None;
                            return self.press(spot, &layout, &waker);
                        }
                        None => {
                            self.leave(None, &waker);
                            self.focus = None;
                        }
                    },
                    MouseKind::Dragged | MouseKind::Up => {
                        if let Some(control) = field
                            && let Some(r) = layout.rect(&Spot::Field(control))
                        {
                            let words = self.words_in(control, r, &layout, scale);
                            if let Some(text) = self.field_of(control) {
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
    /// before its eye and before Saved.
    fn words_in(&self, control: Control, r: Rect, layout: &Layout, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        let mut words = Rect { x: r.x + px(10.), width: r.width - px(20.), ..r };
        if let Control::EnvValue(at) = control
            && self.env.get(usize::from(at)).is_some_and(|row| row.held.is_some() && row.hidden)
        {
            words.width -= px(26.);
        }
        if let Some(saved) = layout.parts.iter().find_map(|(part, at)| (matches!(part, Part::Saved) && at.x > r.x && at.x < r.x + r.width && at.y == r.y).then_some(at.x)) {
            words.width = words.width.min(saved - px(8.) - words.x).max(0);
        }
        words
    }

    /// Scrolls the list so that the chosen row is in view.
    fn reveal(&mut self, layout: &Layout, scale: f64) {
        let Some(at) = layout.rows.iter().position(|(pick, _)| *pick == self.chosen) else { return };
        let top = at as f64 * (ROW + ROW_GAP);
        let room = f64::from(layout.rows_view.height) / scale;
        self.list_top = self.list_top.min(layout.ends(scale).0);
        if top < self.list_top {
            self.list_top = top;
        } else if top + ROW > self.list_top + room {
            self.list_top = top + ROW - room;
        }
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Rect {
        let layout = self.lay_out(size, scale);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        // A page as Settings is.
        if self.inside.is_none() {
            the::page(&mut p, size, layout.sheet, theme);
        }
        let mut caret = Rect::default();
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let focused = |spot: &Spot| self.focus.as_ref() == Some(spot);
        // Add Project, or its "…", in the head's row.
        let buttons = head_buttons();
        page::head(&mut p, &layout.page_head, &page_head(&buttons), self.lit_of(&[(Spot::AddRow, page::Part::Plain(0)), (Spot::PageMore, page::Part::More)]), theme, &mut |_, _, _| {});
        // Its computers: the window's segmented control.
        if let Some(r) = layout.tabs_box {
            let each: Vec<Rect> = layout.tabs.iter().map(|&(_, t)| t).collect();
            let titles: Vec<String> = layout.tabs.iter().map(|&(at, _)| visible(&self.sections[at].title)).collect();
            let words: Vec<&str> = titles.iter().map(String::as_str).collect();
            let chosen = layout.tabs.iter().position(|&(at, _)| at == self.tab);
            let hover = layout.tabs.iter().position(|&(at, _)| lit(&Spot::Tab(at)));
            the::segmented(&mut p, r, &each, &words, chosen, hover, State::REST, theme);
        }
        let hair = p.px(1.).max(1);
        p.fill(Rect { x: layout.sheet.x, y: layout.head.y + layout.head.height, width: layout.sheet.width, height: hair }, 0., theme.edge());
        let Some(section) = self.section() else { return caret };
        if let Some(r) = layout.earlier {
            let words = format!("{} keeps no settings of a project. {}", section.title, super::super::projects::older(&section.connection));
            p.text(r, &words, Style::Quiet, Align::Start, c.secondary);
            return caret;
        }
        p.fill(Rect { x: layout.list.x + layout.list.width, y: layout.body.y, width: hair, height: layout.body.height }, 0., theme.edge());
        // The list.
        let view = layout.rows_view;
        let edge = p.px(2.);
        p.marks.push(Mark::Clip(Some(Rect { x: view.x, y: view.y - edge, width: view.width, height: view.height + 2 * edge })));
        for (pick, r) in &layout.rows {
            let spot = Spot::Row(pick.clone());
            let chosen = *pick == self.chosen || matches!((&self.chosen, pick), (Pick::Cleanup(Some(root)), Pick::Project(other)) if root == other);
            if chosen || lit(&spot) {
                p.fill(*r, scale::HIGHLIGHT, theme.over());
            }
            let left = if layout.tiles { (r.width - p.px(TILE)) / 2 } else { p.px(9.) };
            let tile = Rect { x: r.x + left, y: r.y + (r.height - p.px(TILE)) / 2, width: p.px(TILE), height: p.px(TILE) };
            let x = tile.x + tile.width + p.px(11.);
            let text = Rect { x, width: (r.x + r.width - p.px(10.) - x).max(0), ..*r };
            if layout.tiles {
                match pick {
                    Pick::Project(root) => {
                        let Some(listed) = section.listed(root) else { continue };
                        draw_tile(&mut p, tile, Some(listed.hue), &listed.letters, theme);
                        if listed.missing {
                            p.fill(Rect { x: tile.x + tile.width - p.px(4.), y: tile.y - p.px(2.), width: p.px(6.), height: p.px(6.) }, 3., tint(theme.status_label("blocked"), 0xff));
                        }
                    }
                    Pick::Cleanup(_) => {
                        draw_tile(&mut p, tile, None, "", theme);
                        p.sized(tile, Icon::Trash, 14., c.secondary);
                    }
                    _ => draw_tile(&mut p, tile, None, "", theme),
                }
                continue;
            }
            match pick {
                Pick::Project(root) => {
                    let Some(listed) = section.listed(root) else { continue };
                    draw_tile(&mut p, tile, Some(listed.hue), &listed.letters, theme);
                    p.text(Rect { y: r.y + p.px(6.), height: p.px(18.), ..text }, &visible(&listed.name), Style::Quiet, Align::Start, c.label);
                    let (line, ink) = if listed.missing {
                        ("Its folder is missing".to_owned(), theme.status_label("blocked"))
                    } else if listed.archived {
                        (format!("Archived · {}", the::fit_path(&section.shown(root), Style::Message, text.width - p.px(70.), scale)), c.tertiary)
                    } else if listed.pinned {
                        (format!("Pinned · {}", the::fit_path(&section.shown(root), Style::Message, text.width - p.px(60.), scale)), c.tertiary)
                    } else if listed.workspaces > 1 {
                        (format!("{} workspaces · {}", listed.workspaces, the::fit_path(&section.shown(root), Style::Message, text.width - p.px(90.), scale)), c.tertiary)
                    } else {
                        (the::fit_path(&section.shown(root), Style::Message, text.width, scale), c.tertiary)
                    };
                    p.text(Rect { y: r.y + p.px(24.), height: p.px(16.), ..text }, &line, Style::Message, Align::Start, ink);
                }
                Pick::Cleanup(_) => {
                    draw_tile(&mut p, tile, None, "", theme);
                    p.sized(tile, Icon::Trash, 14., c.secondary);
                    let (count, bytes, more) = work::cleanup_of(section, None);
                    let count_w = if count > 0 { wide(Style::Quiet, &count.to_string(), scale) + p.px(4.) } else { 0 };
                    p.text(Rect { y: r.y + p.px(6.), height: p.px(18.), width: text.width - count_w, ..text }, "Clean up workspaces", Style::Quiet, Align::Start, c.label);
                    if count > 0 {
                        p.text(Rect { y: r.y + p.px(6.), height: p.px(18.), ..text }, &count.to_string(), Style::Quiet, Align::End, c.secondary);
                    }
                    let line = match &section.can_go {
                        None => "Looking for what can go…".to_owned(),
                        Some(Err(_)) => "What can go could not be read".to_owned(),
                        Some(Ok(_)) if count == 0 => "Nothing can go now".to_owned(),
                        Some(Ok(_)) => format!("{count} can go · {}", super::size(bytes, more)),
                    };
                    p.text(Rect { y: r.y + p.px(24.), height: p.px(16.), ..text }, &line, Style::Message, Align::Start, c.tertiary);
                }
                _ => {
                    draw_tile(&mut p, tile, None, "", theme);
                    p.text(Rect { y: r.y + p.px(6.), height: p.px(18.), ..text }, "Defaults for all projects", Style::Quiet, Align::Start, c.label);
                    let line = "What every project follows".to_owned();
                    p.text(Rect { y: r.y + p.px(24.), height: p.px(16.), ..text }, &line, Style::Message, Align::Start, c.tertiary);
                }
            }
        }
        // "1 archived · Show", as a quiet line under the projects.
        if let Some((count, r)) = layout.archived {
            let lit = lit(&Spot::Archived) || focused(&Spot::Archived);
            if lit {
                p.fill(r, scale::HIGHLIGHT, theme.over());
            }
            let ink = if lit { c.label } else { c.secondary };
            if layout.tiles {
                p.sized(r, Icon::Archive, 15., if self.show_archived { c.label } else { ink });
            } else {
                p.text(Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..r }, &archived_words(count, self.show_archived), Style::Message, Align::Start, ink);
            }
        }
        p.marks.push(Mark::Clip(None));
        // A project's head, a line, and its tabs, which do not scroll.
        for (part, r) in &layout.top {
            self.draw_part(&mut p, part, *r, &layout, theme);
        }
        if !layout.top.is_empty() {
            let below = layout.top.iter().map(|(_, r)| r.y + r.height).max().unwrap_or(layout.detail.y);
            let y = (layout.detail.y + p.px(ITEM_HEAD)).max(below) - hair;
            p.fill(Rect { x: layout.detail.x, y, width: layout.detail.width, height: hair }, 0., theme.edge());
        }
        if let (Some(row), Some(section), Some(root)) = (&layout.parts_row, self.section(), self.root()) {
            let (at, tabs) = self.part_tabs(section, root);
            let laid = page::Row { tabs: &tabs, chosen: at.iter().position(|&at| at == self.showing), ..page::Row::default() };
            let pairs: Vec<(Spot, page::Part)> = at.iter().enumerate().map(|(n, &at)| (Spot::Show(at), page::Part::Tab(n))).chain([(Spot::MoreTabs, page::Part::MoreTabs)]).collect();
            page::row(&mut p, row, &laid, self.lit_of(&pairs), theme, &mut |_, _, _| {});
        }
        // The detail.
        let view = layout.detail_view;
        p.marks.push(Mark::Clip(Some(view)));
        for (part, r) in layout.parts.iter().chain(&layout.foot) {
            if layout.foot.iter().any(|(_, at)| at == r) && !matches!(p.marks.last(), Some(Mark::Clip(None))) {
                p.marks.push(Mark::Clip(None));
            }
            if let Some(at) = self.draw_part(&mut p, part, *r, &layout, theme) {
                caret = at;
            }
            if matches!(part, Part::Field(..)) && !layout.foot.iter().any(|(_, at)| at == r) {
                p.marks.push(Mark::Clip(Some(view)));
            }
        }
        if !matches!(p.marks.last(), Some(Mark::Clip(None))) {
            p.marks.push(Mark::Clip(None));
        }
        caret
    }

    fn draw_part(&self, p: &mut Paint<'_, '_>, part: &Part, r: Rect, layout: &Layout, theme: &Theme) -> Option<Rect> {
        let c = &theme.chrome;
        let scale = p.scale;
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let focused = |spot: &Spot| self.focus.as_ref() == Some(spot);
        match part {
            Part::Tile(hue, letters) => draw_tile(p, r, *hue, letters, theme),
            Part::Title(words) => p.text(r, &visible(words), Style::Dialog, Align::Start, c.label),
            Part::Words(words, ink, style) => p.text(r, &visible(words), *style, Align::Start, ink_of(*ink, theme)),
            // Nothing is in capitals but a key cap: a part's title as
            // Settings writes its groups', a column's label in the
            // secondary ink.
            Part::Caption(words) => p.text(r, words, Style::Headline, Align::Start, c.label),
            Part::Check(spot, on, words) => {
                let side = p.px(scale::CHECK);
                let square = Rect { x: r.x, y: r.y + (r.height - side) / 2, width: side, height: side };
                the::check(p, square, *on, State { hover: lit(spot), pressed: false, off: false, focus: focused(spot) }, theme);
                let x = square.x + side + p.px(8.);
                p.text(Rect { x, width: (r.x + r.width - x).max(0), ..r }, words, Style::Quiet, Align::Start, c.label);
            }
            Part::Column(words) => p.text(r, words, Style::Caption, Align::Start, c.secondary),
            Part::Label(words) => p.text(r, words, Style::Quiet, Align::Start, c.secondary),
            Part::Rule => p.fill(r, 0., theme.edge()),
            Part::Saved => p.saved(Rect { x: r.x, width: r.width, ..r }, theme),
            Part::Spinner => p.sized(Rect { width: p.px(16.), ..r }, Icon::Spinner(0), 12., c.tertiary),
            // The window's segmented control, its ground first.
            Part::Ground => {
                p.fill(r, 8., tint(theme.plane(2), 0xff));
                the::edge(p, r, 8., theme.edge());
            }
            Part::Segment(spot, words, chosen) => {
                if focused(spot) {
                    the::ring(p, r, scale::HIGHLIGHT, theme);
                }
                if *chosen {
                    p.fill(r, scale::HIGHLIGHT, theme.over());
                    p.fill(r, scale::HIGHLIGHT, theme.over());
                    the::edge(p, r, scale::HIGHLIGHT, theme.edge());
                } else if lit(spot) {
                    p.fill(r, scale::HIGHLIGHT, theme.over());
                }
                p.text(r, words, Style::Quiet, Align::Center, if *chosen || lit(spot) { c.label } else { c.secondary });
            }
            Part::Switch(spot, on) => the::switch(p, r, *on, State::hover(lit(spot)).focused(focused(spot)), theme),
            Part::Swatch(hue, chosen) => {
                let spot = Spot::Color(*hue);
                if *chosen || focused(&spot) {
                    let edge = p.px(2.);
                    p.fill(Rect { x: r.x - edge, y: r.y - edge, width: r.width + 2 * edge, height: r.height + 2 * edge }, 13., tint(if *chosen { c.label } else { theme.accent() }, 0xff));
                    p.fill(Rect { x: r.x - p.px(1.), y: r.y - p.px(1.), width: r.width + p.px(2.), height: r.height + p.px(2.) }, 12., tint(c.card, 0xff));
                }
                match hue {
                    Some(hue) => {
                        let (ink, _) = theme.hue(*hue);
                        p.fill(r, 11., tint(ink, if lit(&spot) { 0xd0 } else { 0xff }));
                    }
                    None => {
                        p.fill(r, 11., c.tile);
                        p.text(r, "A", Style::Chip, Align::Center, c.secondary);
                    }
                }
            }
            Part::Select(spot, words) => the::select(p, r, &visible(words), State::hover(lit(spot)).focused(focused(spot)), theme),
            // A head's "…": its three dots.
            Part::Button(spot, words, Look::Quiet) if words == "⋯" => {
                let state = State::hover(lit(spot)).focused(focused(spot)).opened(r);
                the::button(p, r, "", None, Kind::Quiet, state, theme);
                p.sized(r, Icon::More, 16., if state.hover { c.label } else { c.secondary });
            }
            Part::Button(spot, words, look) => draw_button(p, r, words, *look, lit(spot), focused(spot), theme),
            Part::Eye(at, open) => {
                let spot = Spot::Eye(*at);
                if lit(&spot) || focused(&spot) {
                    p.fill(r, scale::CONTROL, theme.over());
                }
                let ink = if *open { theme.accent() } else if lit(&spot) { c.label } else { c.secondary };
                p.sized(Rect { x: r.x + (r.width - p.px(15.)) / 2, width: p.px(15.), ..r }, Icon::Eye, 15., ink);
            }
            Part::Cross(spot) => {
                let asks = match spot {
                    Spot::Unset(at) => self.env_removing == Some(*at),
                    Spot::TakeOut(folder) => self.taking_out.as_ref() == Some(folder),
                    _ => false,
                };
                if lit(spot) || focused(spot) {
                    p.fill(Rect { x: r.x + p.px(2.), y: r.y + (r.height - p.px(24.)) / 2, width: p.px(24.), height: p.px(24.) }, scale::CONTROL, theme.over());
                }
                let ink = if asks { theme.status_label("blocked") } else if lit(spot) || focused(spot) { c.label } else { c.tertiary };
                p.sized(Rect { x: r.x + (r.width - p.px(12.)) / 2, width: p.px(12.), ..r }, Icon::Close, 11., ink);
            }
            Part::Tick(id, on, can) => {
                let spot = Spot::Tick(id.clone());
                // The window's check box, in the middle of its place.
                let side = p.px(scale::CHECK);
                let square = Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
                the::check(p, square, *on, State { hover: lit(&spot), pressed: false, off: !can, focus: focused(&spot) }, theme);
            }
            Part::Meter(percent) => {
                p.fill(r, 3., c.tile);
                if *percent >= 0 {
                    let w = (r.width as f64 * (*percent).clamp(0, 100) as f64 / 100.).round() as i32;
                    p.fill(Rect { width: w.max(p.px(6.)), ..r }, 3., tint(theme.accent(), 0xff));
                } else {
                    p.fill(Rect { width: r.width / 5, ..r }, 3., tint(theme.accent(), 0x99));
                }
            }
            Part::Repo(name, private, about) => {
                let spot = Spot::Repo(name.clone());
                if lit(&spot) || focused(&spot) {
                    p.fill(r, scale::HIGHLIGHT, theme.over());
                }
                let x = r.x + p.px(8.);
                let name_w = wide(Style::Quiet, name, scale);
                p.text(Rect { x, width: r.width - p.px(16.), ..r }, &visible(name), Style::Quiet, Align::Start, c.label);
                let mut after = x + name_w + p.px(8.);
                if *private {
                    let w = wide(Style::Note, "Private", scale) + p.px(10.);
                    let chip = Rect { x: after, y: r.y + (r.height - p.px(16.)) / 2, width: w, height: p.px(16.) };
                    p.fill(chip, 5., theme.over());
                    the::edge(p, chip, 5., theme.edge());
                    p.text(chip, "Private", Style::Note, Align::Center, c.secondary);
                    after += w + p.px(8.);
                }
                if !about.is_empty() && after < r.x + r.width - p.px(40.) {
                    p.text(Rect { x: after, width: r.x + r.width - p.px(8.) - after, ..r }, &visible(about), Style::Message, Align::Start, c.tertiary);
                }
            }
            Part::Field(control, hint) => {
                let spot = Spot::Field(*control);
                let has = focused(&spot);
                let refused = self.refused.as_ref().is_some_and(|(key, _)| *key == super::key_of(*control) || matches!(control, Control::EnvName(at) | Control::EnvValue(at) if *key == format!("var:{at}")));
                // The window's field; one its computer refused has the
                // caution's edge.
                the::field(p, r, State::REST.focused(has), theme);
                if refused && !has {
                    the::edge_of(p, r, scale::CONTROL, 1.5, tint(theme.status_label("blocked"), 0xff));
                }
                let inner = self.words_in(*control, r, layout, p.scale);
                if let Control::EnvValue(at) = control
                    && let Some(row) = self.env.get(usize::from(*at))
                    && row.held.is_some()
                    && row.hidden
                    && !row.shown
                    && row.value.value.is_empty()
                    && !has
                {
                    p.text(inner, super::DOTS, Style::Mono, Align::Start, c.tertiary);
                    return None;
                }
                // A field's own clip is its rect alone: one the pane shows
                // in part is drawn as plain text, which the pane clips.
                let view = layout.detail_view;
                let whole = r.y >= view.y && r.y + r.height <= view.y + view.height;
                if let Some(field) = self.field_ref(*control) {
                    if !whole {
                        let (text, ink) = if field.value.is_empty() { (hint.as_str(), c.secondary) } else { (field.value.as_str(), c.label) };
                        p.text(inner, text, face(*control), Align::Start, ink);
                    } else if let Some(at) = field.paint_in(face(*control), p, theme, inner, has, hint) {
                        return Some(at);
                    }
                } else {
                    p.text(inner, hint, face(*control), Align::Start, c.secondary);
                }
            }
        }
        None
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let layout = self.lay_out(size, scale);
        let mut out = String::new();
        let shown = match &self.chosen {
            Pick::All => "all".to_owned(),
            Pick::Project(root) => format!("project {}", seam_name(root)),
            Pick::Add => match (self.adding.folder, self.adding.address) {
                (true, _) => "add folder".into(),
                (_, true) => "add address".into(),
                _ => "add new".into(),
            },
            Pick::Cleanup(of) => format!("cleanup {}", of.as_deref().map_or("all", seam_name)),
        };
        let _ = writeln!(out, "projects page {} | {shown}", layout.sheet);
        let Some(section) = self.section() else { return out };
        for &(at, r) in &layout.tabs {
            let _ = writeln!(out, "projects-tab {} {r}{} | {}", self.sections[at].computer, if at == self.tab { " chosen" } else { "" }, self.sections[at].title);
        }
        if section.earlier {
            let _ = writeln!(out, "projects-earlier {} | {}", section.computer, super::super::projects::older(&section.connection));
            return out;
        }
        let focused = |spot: &Spot| if self.focus.as_ref() == Some(spot) { " focused" } else { "" };
        for (pick, r) in &layout.rows {
            let chosen = if *pick == self.chosen { " chosen" } else { "" };
            match pick {
                Pick::Project(root) => {
                    let Some(listed) = section.listed(root) else { continue };
                    let missing = if listed.missing { " missing" } else { "" };
                    let missing = format!("{missing}{}{}", if listed.pinned { " pinned" } else { "" }, if listed.archived { " archived" } else { "" });
                    let _ = writeln!(out, "projects-row {} {r}{chosen}{missing} | {} | {} | {}", seam_name(root), listed.name, listed.letters, crate::projects::settings::COLORS.get(listed.hue).copied().unwrap_or_default());
                }
                Pick::Cleanup(_) => {
                    let (count, bytes, more) = work::cleanup_of(section, None);
                    let _ = writeln!(out, "projects-row cleanup {r}{chosen} | Clean up workspaces | {count} | {}", super::size(bytes, more));
                }
                _ => {
                    let _ = writeln!(out, "projects-row all {r}{chosen} | All Projects");
                }
            }
        }
        if let Some((count, r)) = layout.archived {
            let _ = writeln!(out, "button projects-archived {r}{} {}", focused(&Spot::Archived), archived_words(count, self.show_archived));
        }
        // Add Project in the head, or the head's "…" that holds it.
        if let Some(r) = layout.rect(&Spot::AddRow) {
            let _ = writeln!(out, "button projects-add {r}{}", focused(&Spot::AddRow));
        }
        if let Some(r) = layout.rect(&Spot::PageMore) {
            let _ = writeln!(out, "button projects-page-more {r}{} | Add Project", focused(&Spot::PageMore));
        }
        // A project's tabs: the word of each, and which shows.
        if let (Some(row), Some(section), Some(root)) = (&layout.parts_row, self.section(), self.root()) {
            let (places, tabs) = self.part_tabs(section, root);
            for &(part, r) in &row.spots.parts {
                match part {
                    page::Part::Tab(n) => {
                        let (at, tab) = (places[n], &tabs[n]);
                        let (key, _) = work::TABS[at];
                        let words = tab.count.map_or_else(|| tab.words.to_owned(), |n| format!("{} {n}", tab.words));
                        let _ = writeln!(out, "projects-part {key} {r}{}{} | {words}", if at == self.showing { " chosen" } else { "" }, focused(&Spot::Show(at)));
                    }
                    page::Part::MoreTabs => {
                        let folded: Vec<&str> = row.tabs_folded.iter().map(|&n| tabs[n].words).collect();
                        let _ = writeln!(out, "projects-part more {r}{} | {}", focused(&Spot::MoreTabs), folded.join(", "));
                    }
                    _ => {}
                }
            }
        }
        for (part, r) in layout.top.iter().chain(&layout.parts).chain(&layout.foot) {
            let visible_now = layout.foot.iter().chain(&layout.top).any(|(_, at)| at == r) || (r.y + r.height > layout.detail_view.y && r.y < layout.detail_view.y + layout.detail_view.height);
            let hidden = if visible_now { "" } else { " hidden" };
            match part {
                Part::Title(words) => {
                    let _ = writeln!(out, "projects-title {r} | {words}");
                }
                Part::Words(words, ink, _) => {
                    let ink = match ink {
                        Ink::Blocked => " warning",
                        Ink::Done => " done",
                        _ => "",
                    };
                    let _ = writeln!(out, "projects-says {r}{ink}{hidden} | {words}");
                }
                Part::Caption(words) => {
                    let _ = writeln!(out, "projects-caption {r}{hidden} | {words}");
                }
                Part::Check(spot, on, words) => {
                    let what = match spot {
                        Spot::SetupOn(at) => super::nth("setup-runs", *at),
                        Spot::Hide(at) => format!("hidden-{at}"),
                        Spot::Switch(key) => (*key).to_owned(),
                        _ => "check".to_owned(),
                    };
                    let _ = writeln!(out, "projects-check {what} {r} {}{}{hidden} | {words}", if *on { "on" } else { "off" }, focused(spot));
                }
                Part::Label(words) => {
                    let _ = writeln!(out, "projects-label {r}{hidden} | {words}");
                }
                Part::Field(control, hint) => {
                    let spot = Spot::Field(*control);
                    let value = match control {
                        Control::EnvValue(at) if self.env.get(usize::from(*at)).is_some_and(|row| row.hidden && !row.shown && row.value.value.is_empty()) => "dotted".to_owned(),
                        _ => self.field_ref(*control).map(|field| field.value.clone()).unwrap_or_default(),
                    };
                    let _ = writeln!(out, "projects-field {} {r}{}{hidden} | {value} | {hint}", control.word(), focused(&spot));
                }
                Part::Switch(spot, on) => {
                    let Spot::Switch(key) = spot else { continue };
                    let _ = writeln!(out, "projects-switch {} {r}{}{hidden} | {}", key.replace(':', "-"), focused(spot), if *on { "on" } else { "off" });
                }
                Part::Swatch(hue, chosen) => {
                    let name = hue.and_then(|hue| COLORS.get(hue)).copied().unwrap_or("Automatic").to_lowercase();
                    let _ = writeln!(out, "projects-color {name} {r}{}{hidden}", if *chosen { " chosen" } else { "" });
                }
                Part::Segment(spot, words, chosen) => {
                    let what = match spot {
                        Spot::Share(at, path, how) => format!("{}-{}-{how}", super::nth("share", *at), path.replace('/', "-")),
                        Spot::Mode(way) => format!("mode-{}", ["folder", "address", "new"][usize::from(*way).min(2)]),
                        Spot::Ignore(kind) => format!("ignore-{kind}"),
                        Spot::Private(private) => format!("visibility-{}", if *private { "private" } else { "public" }),
                        Spot::PublishAs(private) => format!("publish-{}", if *private { "private" } else { "public" }),
                        _ => continue,
                    };
                    let _ = writeln!(out, "projects-choice {what} {r}{}{}{hidden} | {words}", if *chosen { " chosen" } else { "" }, focused(spot));
                }
                Part::Select(spot, words) => {
                    let what = match spot {
                        Spot::Default(key) => format!("default-{key}"),
                        Spot::Start(at) => super::nth("start", *at),
                        _ => continue,
                    };
                    let _ = writeln!(out, "projects-select {what} {r}{}{hidden} | {words}", focused(spot));
                }
                Part::Button(spot, words, _) => {
                    let what = match spot {
                        Spot::Act(act) => act.word(),
                        Spot::Follow(key) => format!("follow-{key}"),
                        Spot::ResetDefault(key) => format!("reset-{key}"),
                        _ => continue,
                    };
                    let _ = writeln!(out, "button projects-{what} {r}{}{hidden} | {words}", focused(spot));
                }
                Part::Eye(at, open) => {
                    let _ = writeln!(out, "button projects-eye-{at} {r}{}{hidden}", if *open { " open" } else { "" });
                }
                Part::Cross(spot) => {
                    let what = match spot {
                        Spot::Unset(at) => format!("unset-{at}"),
                        Spot::TakeOut(folder) => format!("take-out-{}", seam_name(folder)),
                        _ => continue,
                    };
                    let _ = writeln!(out, "button projects-{what} {r}{hidden}");
                }
                Part::Tick(id, on, can) => {
                    let name = section.cleanup.as_ref().and_then(|c| c.as_ref().ok()).and_then(|c| c.items.iter().find(|gone| gone.id == *id)).map(|gone| gone.name.replace(' ', "-")).unwrap_or_default();
                    let _ = writeln!(out, "projects-tick {name} {r} {}{}{hidden}", if *on { "on" } else { "off" }, if *can { "" } else { " held" });
                }
                Part::Repo(name, private, _) => {
                    let _ = writeln!(out, "projects-repo {name} {r}{}{hidden}", if *private { " private" } else { "" });
                }
                Part::Saved => {
                    let _ = writeln!(out, "projects-saved {r}");
                }
                Part::Spinner => {
                    let _ = writeln!(out, "projects-waiting {r}");
                }
                Part::Meter(percent) => {
                    let _ = writeln!(out, "projects-meter {r} {percent}");
                }
                _ => {}
            }
        }
        out
    }
}

/// What a branch pattern makes of a workspace called "fix login".
/// A remote as a person reads it: github.com/owner/name for an HTTPS or an
/// SSH address, other ones as they are.
fn remote_shown(remote: &str) -> String {
    let bare = remote.trim().trim_end_matches('/').trim_end_matches(".git");
    if let Some((scheme, rest)) = bare.split_once("://") {
        if ["https", "http", "ssh", "git"].iter().any(|known| scheme.eq_ignore_ascii_case(known)) {
            return rest.rsplit_once('@').map_or(rest, |(_, host)| host).to_owned();
        }
        return bare.to_owned();
    }
    match bare.split_once(':') {
        Some((login, path)) if login.contains('@') && !path.starts_with('/') => format!("{}/{path}", login.rsplit_once('@').map_or(login, |(_, host)| host)),
        _ => bare.to_owned(),
    }
}

fn branch_line(pattern: &str, user: &str) -> String {
    let user = if user.is_empty() { "you" } else { user };
    let example = pattern.replace("{name}", "fix-login").replace("{user}", user);
    format!("A workspace called fix login gets the branch {example}. {{name}} is its name, {{user}} your GitHub name.")
}

/// When a time was, from `now`, as a person says it.
fn when(at: u64, now: u64) -> String {
    let now = if now == 0 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) } else { now };
    let days = now.saturating_sub(at) / 86_400;
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        n => format!("{n} days ago"),
    }
}

fn face(control: Control) -> Style {
    if matches!(control, Control::EnvName(_) | Control::EnvValue(_) | Control::Branch | Control::AllBranch) { Style::Mono } else { Style::Quiet }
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

/// A project's tile as the Sidebar draws it: its colour faint under its
/// letters; All Projects' and Add Project's plain.
fn draw_tile(p: &mut Paint<'_, '_>, at: Rect, hue: Option<usize>, letters: &str, theme: &Theme) {
    let c = &theme.chrome;
    let radius = f64::from(at.width) / p.scale * 0.28;
    match hue {
        Some(hue) => {
            let (ink, under) = theme.hue(hue);
            p.fill(at, radius, under);
            let style = if at.width > p.px(36.) {
                Style::Dialog
            } else if at.width > p.px(26.) {
                Style::Heading
            } else {
                Style::Chip
            };
            p.text(at, letters, style, Align::Center, ink);
        }
        None => {
            p.fill(at, radius, c.tile);
            match letters {
                "+" => p.sized(at, Icon::Plus, f64::from(at.width) / p.scale * 0.5, c.secondary),
                // The workspaces, as the list marks each of them.
                "branches" => p.sized(at, Icon::Branch, f64::from(at.width) / p.scale * 0.5, c.secondary),
                _ => p.sized(at, Icon::Folder, f64::from(at.width) / p.scale * 0.55, c.secondary),
            }
        }
    }
}

/// A button: plain on the tile's ground, the accent's, quiet, or red, as
/// the Agents page draws its own.
fn draw_button(p: &mut Paint<'_, '_>, r: Rect, words: &str, look: Look, lit: bool, focused: bool, theme: &Theme) {
    // Each way of the page has one main action in sight: in blue.
    let kind = match look {
        Look::Plain => Kind::Plain,
        Look::Primary => Kind::Main,
        Look::Danger => Kind::Danger,
        Look::Quiet => Kind::Quiet,
    };
    let (icon, words) = the::signed(words);
    the::button(p, r, words, icon, kind, State::hover(lit).focused(focused), theme);
}

/// Why a clone failed, as a person reads it: the reason first, what it
/// means, the steps it offers, and Git's own words with no folder of the
/// computer's in them. The three common causes are named apart, as T3
/// Code's clone toast and Orca's GitHub errors do.
struct Failure {
    reason: &'static str,
    line: &'static str,
    sign_in: bool,
    /// What Moonship left on the disk, where it left something.
    kept: Option<String>,
    git: String,
}

impl Failure {
    fn read(said: &str, address: &str) -> Failure {
        // The Core ends what it says with what it left: kept apart.
        let (git, kept) = match said.find("A folder is at ") {
            Some(at) => (said.get(..at).unwrap_or(said), said.get(at..).map(|kept| kept.trim().to_owned())),
            None => (said, None),
        };
        let low = git.to_ascii_lowercase();
        let github = address.contains("github.com") || !address.contains([':', '.']) && address.contains('/');
        let has = |words: &[&str]| words.iter().any(|word| low.contains(word));
        let (reason, line, sign_in) = if has(&["could not resolve host", "connection timed out", "failed to connect", "network is unreachable", "connection refused", "operation timed out", "could not connect", "connection reset", "unable to access"]) && !has(&["403", "401", "not found"]) {
            ("The network did not answer.", "The repository’s host could not be reached from this computer. Check the connection, then try again.", false)
        } else if has(&["authentication failed", "could not read username", "could not read password", "could not read from remote repository", "permission denied", "terminal prompts disabled", "host key verification failed", "403", "401"]) {
            ("This account cannot read it: sign in with GitHub.", "The host asked who is cloning and did not take the answer. Signed in with an account that may read it, the clone goes through.", github)
        } else if has(&["not found", "does not exist", "does not appear to be a git repository", "no such repository"]) {
            ("No repository at that address.", if github { "GitHub answered, but nothing is there, or it is private and this account cannot read it." } else { "The host answered, but no repository is there. Check the address." }, github)
        } else {
            ("The clone did not end.", "Git stopped before the repository was here. What it said is under Details.", false)
        };
        // Where Git cloned into is the Core's own folder: not shown.
        let git = git.lines().map(str::trim_end).filter(|line| !line.is_empty() && !line.starts_with("Cloning into")).collect::<Vec<_>>().join("\n");
        Failure { reason, line, sign_in, kept, git }
    }
}


/// Add Project, in the head's row: plain, with its +.
fn head_buttons() -> [page::Button<'static>; 1] {
    [page::Button { icon: Some(Icon::Plus), ..page::Button::words("Add Project") }]
}

/// The page's part of Settings' head: no name of its own, Settings has it.
fn page_head<'a>(buttons: &'a [page::Button<'a>]) -> page::Head<'a> {
    page::Head { plain: buttons, ..page::Head::default() }
}

/// What the line of the archived projects says.
fn archived_words(count: usize, shown: bool) -> String {
    if shown { format!("{count} archived · Hide") } else { format!("{count} archived · Show") }
}

/// An address of a repository that was copied, to offer in Add Project.
fn pasted_address(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.len() > 512 || text.contains(char::is_whitespace) {
        return None;
    }
    let address = crate::projects::address::read(text, crate::projects::address::Protocol::Https).ok()?;
    // A folder of this computer is no address to clone from.
    (!address.local).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::super::Section;
    use super::*;
    use crate::app::connection::Connection;

    fn page(chosen: Pick) -> ProjectsPage {
        let mut section = Section::new("local".into(), "This Mac".into(), Connection::default(), true);
        section.projects = vec![Listed { root: "/code/orbit".into(), name: "orbit".into(), letters: "OR".into(), git: true, ..Listed::default() }];
        let body = r#"{"version":1,"root":"/code/orbit","name":"","color":"","mark":"","workspaces":"","branch":null,"start":"","shared":[],"variables":[{"name":"API_URL","value":"x"},{"name":"STRIPE_SECRET_KEY","hidden":true}],"ports":true,"cleanup":{},"all":{"projects":"","byOwner":false,"workspaces":"","branch":null,"cleanup":{}},"defaults":{"projects":"~/Developer","workspaces":"~/Moonship Workspaces","branch":"ms/{name}","merged":true,"days":30,"auto":false}}"#;
        let (told, all) = super::super::read_told(body).unwrap();
        section.told.insert("/code/orbit".into(), told);
        section.all = Some(all);
        section.about.insert("/code/orbit".into(), Ok(About { shown: "~/code/orbit".into(), default: "main".into(), candidates: vec![("node_modules".into(), 412_000_000, false)], cheap: true, user: "tester".into(), ..About::default() }));
        section.programs.insert("/code/orbit".into(), vec![("core.hookspath".into(), ".husky".into()), ("filter.nbstripout.clean".into(), "\"/usr/local/bin/python3\" -m nbstripout".into())]);
        let mut page = ProjectsPage::new(vec![section], chosen);
        page.fill(true);
        page
    }

    /// The same project with four repositories: its own, one with a long name,
    /// one whose folder is gone and one inside its folder, which holds two
    /// more that it does not have.
    fn of_several(chosen: Pick) -> ProjectsPage {
        let mut page = page(chosen);
        let section = &mut page.sections[0];
        section.several = true;
        let one = |n: usize, name: &str, folder: &str| super::super::Its { id: format!("{n:032}"), name: name.into(), folder: folder.into(), missing: name == "site" };
        let all = vec![one(1, "orbit", "/code/orbit"), one(2, "customer-notifications-service", "/work/customer-notifications-service"), one(3, "site", "/code/site"), one(4, "engine", "/code/orbit/engine")];
        let (told, about) = (section.told["/code/orbit"].clone(), section.about["/code/orbit"].clone());
        for (n, one) in all.iter().enumerate() {
            let folder = &one.folder;
            section.told.insert(folder.clone(), super::super::Told { start: if n == 1 { "develop".into() } else { String::new() }, ..told.clone() });
            section.about.insert(folder.clone(), about.clone());
            section.setups.insert(folder.clone(), Ok(Some((format!("make {n}"), true, String::new()))));
            section.programs.insert(folder.clone(), if n == 1 { vec![("core.hookspath".into(), ".husky".into())] } else { Vec::new() });
        }
        section.projects[0].repositories = all.clone();
        section.holds.insert("/code/orbit".into(), Ok(super::super::Holds { all, found: vec!["/code/orbit/tools".into(), "/code/orbit/vendor".into()], unread: false }));
        page.fill(true);
        page
    }

    /// What the project's tab says from the top down, its fields and ticks
    /// left out.
    fn says(page: &ProjectsPage, size: (usize, usize)) -> Vec<String> {
        let layout = page.lay_out(size, 1.);
        let of = |(part, _): &(Part, Rect)| match part {
            Part::Words(words, ..) | Part::Label(words) | Part::Caption(words) | Part::Button(_, words, _) | Part::Select(_, words) => Some(words.clone()),
            Part::Cross(_) => Some("×".to_owned()),
            _ => None,
        };
        layout.parts.iter().filter_map(of).collect()
    }

    fn apart(one: &Rect, other: &Rect) -> bool {
        one.x + one.width <= other.x || other.x + other.width <= one.x || one.y + one.height <= other.y || other.y + other.height <= one.y
    }

    #[test]
    fn no_two_things_to_press_on_the_page_overlap_and_all_stay_on_the_sheet_in_any_window() {
        let picks = [Pick::All, Pick::Add, Pick::Cleanup(None)].into_iter().map(|pick| (pick, 0, page as fn(Pick) -> ProjectsPage));
        // A project's page, on each of its tabs, with one repository and with
        // several, one of which is asked about.
        let tabs = (0..work::TABS.len()).flat_map(|at| [page as fn(Pick) -> ProjectsPage, of_several].map(|of| (Pick::Project("/code/orbit".into()), at, of)));
        for (pick, showing, page) in picks.chain(tabs) {
            for (size, scale) in [((1360, 850), 1.), ((2720, 1700), 2.), ((1000, 740), 1.), ((760, 700), 1.), ((700, 850), 1.), ((560, 420), 1.), ((480, 640), 1.), ((360, 600), 1.)] {
                // Alone, and in Settings as it is laid out there.
                for inside in [None, Some(crate::app::settings_screen::Place::of(crate::app::settings_screen::Section::Projects, size, scale))] {
                let mut page = page(pick.clone());
                page.showing = showing;
                page.inside = inside;
                page.taking_out = Some("/code/site".into());
                let layout = page.lay_out(size, scale);
                // Nothing of the detail runs out of it, and what is typed in
                // has room for it.
                for (part, r) in &layout.parts {
                    assert!(r.x >= layout.detail.x && r.x + r.width <= layout.detail.x + layout.detail.width, "{pick:?} {showing} {size:?}: {part:?} {r:?} leaves {:?}", layout.detail);
                    assert!(!matches!(part, Part::Field(..)) || r.width >= (76. * scale) as i32, "{pick:?} {showing} {size:?}: {part:?} {r:?}");
                }
                let spots: Vec<(Spot, Rect)> = layout.spots().into_iter().filter(|(spot, _)| !matches!(spot, Spot::Row(_))).collect();
                for (at, (one, a)) in spots.iter().enumerate() {
                    assert!(a.x >= layout.sheet.x && a.x + a.width <= layout.sheet.x + layout.sheet.width, "{pick:?} {size:?}: {one:?} {a:?} leaves the sheet");
                    for (other, b) in &spots[at + 1..] {
                        // An eye stands inside its value, which it is pressed before.
                        if matches!((one, other), (Spot::Field(Control::EnvValue(_)), Spot::Eye(_))) {
                            continue;
                        }
                        assert!(apart(a, b), "{pick:?} {showing} {size:?}: {one:?} {a:?} and {other:?} {b:?}");
                    }
                }
                }
            }
        }
    }

    /// The tick under a project's variables, and what an earlier Moonship
    /// has in its place.
    #[test]
    fn whether_workspaces_have_ports_stands_under_the_variables_or_what_to_update_for_it() {
        let mut page = page(Pick::Project("/code/orbit".into()));
        page.showing = 3;
        let said = |page: &mut ProjectsPage, ports: Option<bool>| {
            page.sections[0].told.get_mut("/code/orbit").unwrap().ports = ports;
            let parts = page.lay_out((1360, 850), 1.).parts;
            let tick = parts.iter().find_map(|(part, _)| if let Part::Check(Spot::Switch("ports"), on, words) = part { Some((*on, words.clone())) } else { None });
            (tick, parts.iter().any(|(part, _)| matches!(part, Part::Words(words, ..) if words == "Update Moonship on this computer to give each workspace ports of its own.")))
        };
        let words = "Give each workspace ports of its own".to_owned();
        assert_eq!(said(&mut page, Some(true)), (Some((true, words.clone())), false));
        assert_eq!(said(&mut page, Some(false)), (Some((false, words)), false));
        assert_eq!(said(&mut page, None), (None, true));
    }

    #[test]
    fn the_variables_say_who_has_them_and_that_codex_has_them_in_a_chat_alone_in_any_window() {
        for name in ["orbit", "the shop and all of its many small services"] {
            for (size, scale) in [((1360, 850), 1.), ((2720, 1700), 2.), ((1000, 740), 1.), ((560, 420), 1.), ((360, 600), 1.)] {
                let mut page = page(Pick::Project("/code/orbit".into()));
                page.sections[0].projects[0].name = name.into();
                page.showing = 3;
                page.inside = Some(crate::app::settings_screen::Place::of(crate::app::settings_screen::Section::Projects, size, scale));
                let parts = page.lay_out(size, scale).parts;
                let lines: Vec<(&str, i32)> = parts.iter().filter_map(|(part, r)| if let Part::Words(words, _, Style::Message) = part { Some((words.as_str(), r.width)) } else { None }).collect();
                let all = lines.iter().map(|(words, _)| *words).collect::<Vec<_>>().join(" ");
                assert!(all.contains(&format!("Given to every Terminal, agent and action of {name}. Codex’s commands have them in a chat, but not in a Terminal.")), "{size:?}: {all}");
                assert!(lines.iter().all(|(words, room)| wide(Style::Message, words, scale) <= *room), "{size:?}: cut: {lines:?}");
            }
        }
    }

    #[test]
    fn every_button_of_the_page_is_in_title_case() {
        let picks = [Pick::All, Pick::Add, Pick::Cleanup(None)].into_iter().map(|pick| (pick, 0));
        let tabs = (0..work::TABS.len()).map(|at| (Pick::Project("/code/orbit".into()), at));
        let mut seen = Vec::new();
        for (pick, showing) in picks.chain(tabs) {
            let mut page = of_several(pick);
            page.showing = showing;
            let layout = page.lay_out((1360, 850), 1.);
            seen.extend(layout.parts.iter().filter_map(|(part, _)| if let Part::Button(_, words, _) = part { Some(words.clone()) } else { None }));
        }
        for words in ["+ Add Variable", "Import .env…", "Ask Again Before Running Them", "What Runs…", "Add Repository…"] {
            assert!(seen.iter().any(|said| said == words), "{words}: {seen:?}");
        }
        // Short words of a title stay small: "of", "to", "with".
        let low = |words: &str| words.split(' ').any(|word| word.chars().count() > 4 && word.starts_with(char::is_lowercase));
        assert!(!seen.iter().any(|words| low(words)), "{seen:?}");
    }

    #[test]
    fn every_heading_of_the_page_is_in_title_case() {
        let mut seen = Vec::new();
        for pick in [Pick::All, Pick::Add, Pick::Cleanup(None)] {
            let mut page = page(pick);
            let section = &mut page.sections[0];
            section.starts = Some(vec![]);
            section.clones = vec![super::super::Cloning::default()];
            section.cleanup = Some(Ok(super::super::Cleanup { items: vec![super::super::Gone::default()], ..Default::default() }));
            (page.adding.folder, page.adding.address) = (false, true);
            seen.extend(page.lay_out((1360, 850), 1.).parts.into_iter().filter_map(|(part, _)| if let Part::Caption(words) = part { Some(words) } else { None }));
        }
        // Those of a project with several repositories, but for their names.
        for showing in [0, 1] {
            let mut page = of_several(Pick::Project("/code/orbit".into()));
            page.showing = showing;
            seen.extend(page.lay_out((1360, 850), 1.).parts.into_iter().filter_map(|(part, _)| if let Part::Caption(words) = part { Some(words) } else { None }));
        }
        assert_eq!(seen, ["New Work", "Adding Projects", "New Workspaces", "Cleanup", "Clones", "Another Repository", "The Others", "Starts From", "Found in This Folder"]);
        assert!(seen.iter().all(|heading| crate::app::settings_screen::titled(heading)));
    }

    #[test]
    fn a_project_shows_one_tab_at_a_time_under_its_head_and_keeps_remove_in_its_menu() {
        let place = crate::app::settings_screen::Place::of(crate::app::settings_screen::Section::Projects, (1360, 850), 1.);
        let mut page = page(Pick::Project("/code/orbit".into()));
        page.inside = Some(place);
        let layout = page.lay_out((1360, 850), 1.);
        // Add Project in the head's row; the seven tabs under the project's
        // head; New Work's rows, and none of another tab's.
        let add = layout.rect(&Spot::AddRow).expect("Add Project");
        assert!(add.y >= place.area.y && add.y + add.height <= place.area.y + place.head, "{add:?}");
        let row = layout.parts_row.as_ref().expect("the tabs");
        assert_eq!((0..work::TABS.len()).filter(|&at| row.spots.rect(page::Part::Tab(at)).is_some()).count(), 7);
        let says = |layout: &Layout| layout.parts.iter().filter_map(|(part, _)| if let Part::Label(words) = part { Some(words.clone()) } else { None }).collect::<Vec<_>>();
        assert_eq!(says(&layout), ["Folder", "Branch name", "Starts from"]);
        page.showing = 7;
        assert_eq!(says(&page.lay_out((1360, 850), 1.)), ["Name", "Colour", "Mark"]);
        // Its menu: what is done to it, then Remove from Moonship… alone
        // after a rule; nothing of it is in the page.
        let menu: Vec<String> = page.more_menu().into_iter().map(|(words, _)| words).collect();
        assert!(menu.ends_with(&["Clean Up Workspaces…".into(), String::new(), "Remove from Moonship…".into()]), "{menu:?}");
        for at in 0..work::TABS.len() {
            page.showing = at;
            let layout = page.lay_out((1360, 850), 1.);
            assert!(!layout.parts.iter().any(|(part, _)| matches!(part, Part::Button(Spot::Act(Act::Remove | Act::Archive), ..))), "{at}");
        }
    }

    /// Each repository has its row: the project's own stays, any other goes
    /// with a second press on its ×, one whose folder is gone too; what the
    /// folder holds besides can be added, and any other folder.
    #[test]
    fn a_project_lists_its_repositories_with_what_takes_one_out_and_what_adds_one() {
        let mut page = of_several(Pick::Project("/code/orbit".into()));
        page.showing = 1;
        let its = |page: &ProjectsPage| {
            let all = says(page, (1360, 850));
            let at = all.iter().position(|words| words.starts_with("An agent gets all of them.")).unwrap();
            all[at + 1..].join(" | ").replace("and each has its own pull request. | ", "")
        };
        let own = "orbit | /code/orbit | The project’s own | customer-notifications-service | /work/customer-notifications-service | × | site | Its folder is not there: /code/site | × | ";
        let rest = "engine | /code/orbit/engine | × | Found in This Folder | tools | /code/orbit/tools | Add | vendor | /code/orbit/vendor | Add | Add Repository…";
        assert_eq!(its(&page), format!("{own}{rest}"));
        // Pressed once it asks, and another one then asks for itself.
        assert!(matches!(page.take_out("/code/orbit/engine".into()), Outcome::Stay));
        assert!(matches!(page.take_out("/code/site".into()), Outcome::Stay));
        assert_eq!(its(&page), format!("{own}Take it out of this project? Press × again. Nothing on the disk changes. | {rest}"));
        // What of it is not saved is said there, as the window tells it.
        let site = page.sections[0].holds["/code/orbit"].as_ref().unwrap().all.iter().find(|one| one.name == "site").unwrap().id.clone();
        assert_eq!(page.asks_to_take_out(), Some(site.as_str()));
        page.tell_unsaved("1 open file with changes you did not save.".into());
        assert_eq!(its(&page), format!("{own}Take it out of this project? Press × again. Nothing on the disk changes. | 1 open file with changes you did not save. | {rest}"));
        assert!(matches!(page.take_out("/code/site".into()), Outcome::TakeOut(root, one) if root == "/code/orbit" && one.name == "site"));
        assert_eq!((its(&page), page.asks_to_take_out()), (format!("{own}{rest}"), None));
        // Kept in a file that does not read, nothing of them is changed.
        let holds = page.sections[0].holds.get_mut("/code/orbit").unwrap().as_mut().unwrap();
        (holds.unread, holds.found) = (true, Vec::new());
        assert!(its(&page).ends_with("The list of repositories could not be read. It was left as it is."), "{}", its(&page));
    }

    /// With one repository the tab is the way to a second; until they are
    /// read it has those of the list, so that nothing moves under the
    /// pointer; an earlier Moonship there says what to do first.
    #[test]
    fn a_project_of_one_repository_can_get_another_where_its_computer_keeps_several() {
        let mut page = page(Pick::Project("/code/orbit".into()));
        page.showing = 1;
        let last = |page: &ProjectsPage, n: usize| {
            let all = says(page, (1360, 850));
            all[all.len() - n..].to_vec()
        };
        assert_eq!(last(&page, 1), ["Update Moonship on this computer to have several repositories in a project."]);
        page.sections[0].several = true;
        assert_eq!(last(&page, 4), ["orbit", "/code/orbit", "The project’s own", "Reading its repositories…"]);
        let one = super::super::Its { id: "1".into(), folder: "/code/orbit".into(), ..Default::default() };
        page.sections[0].holds.insert("/code/orbit".into(), Ok(super::super::Holds { all: vec![one], ..Default::default() }));
        assert_eq!(last(&page, 4), ["orbit", "/code/orbit", "The project’s own", "Add Repository…"]);
        let layout = page.lay_out((1360, 850), 1.);
        let tab = |page: &ProjectsPage| page.part_tabs(&page.sections[0], "/code/orbit").1.into_iter().find(|tab| tab.words == "Repositories").map(|tab| tab.count);
        assert_eq!(tab(&page), Some(None));
        // Elsewhere on its page nothing is said of repositories.
        page.showing = 0;
        assert_eq!(tab(&page), None);
        page.showing = 1;
        assert!(layout.rect(&Spot::Act(Act::AddRepository(None))).is_some());
        // A folder without Git that holds many has none of them by itself.
        let holds = page.sections[0].holds.get_mut("/code/orbit").unwrap().as_mut().unwrap();
        (holds.all, holds.found) = (Vec::new(), (0..31).map(|n| format!("/code/orbit/r{n}")).collect());
        let all = says(&page, (1360, 850));
        let at = all.iter().position(|words| words == "31 repositories are in this folder.").expect("how many there are");
        assert_eq!(all[at + 1..at + 5], ["Found in This Folder", "r0", "/code/orbit/r0", "Add"]);
        page.sections[0].holds.insert("/code/orbit".into(), Ok(Default::default()));
        assert_eq!(last(&page, 2), ["No Git repository is in this project now.", "Add Repository…"]);
    }

    /// Of a piece of work in several repositories the branch stays in each that
    /// has commits nowhere else, and it is said so.
    #[test]
    fn what_a_cleanup_keeps_of_several_repositories_is_said_of_each() {
        let mut page = of_several(Pick::Cleanup(None));
        let gone = |id: &str, commits: u64| super::super::Gone { id: id.into(), name: id.into(), root: "/code/orbit".into(), key: "k".into(), holds: "commits found only there".into(), commits, ..Default::default() };
        let section = &mut page.sections[0];
        section.cleanup = Some(Ok(super::super::Cleanup { items: vec![gone("one", 2), gone("first", 1), gone("both", 3)], ..Default::default() }));
        section.works.extend(["first".to_owned(), "both".into()]);
        page.ticks.extend(["one".to_owned(), "first".into(), "both".into()]);
        let all = says(&page, (1360, 850)).join(" ");
        for words in ["Its branch stays, with the 2 commits found only there.", "Its branch stays in the repository with the commit found only there.", "Its branch stays in each repository with commits found only there, 3 in all."] {
            assert_eq!(all.matches(words).count(), 1, "{words}: {all}");
        }
    }

    /// What a repository has of its own is under its name where there are
    /// several: its setup and what is copied, the branch new work starts
    /// from, and what it runs. A project of one has them as it always did.
    #[test]
    fn the_setup_the_start_and_the_hooks_of_each_repository_stand_under_its_name() {
        let mut page = of_several(Pick::Project("/code/orbit".into()));
        let after = |page: &ProjectsPage, words: &str| {
            let all = says(page, (1360, 850));
            let at = all.iter().position(|said| said == words).unwrap_or_else(|| panic!("{words}: {all:?}"));
            all[at + 1..].to_vec()
        };
        let starts = after(&page, "Starts From");
        assert_eq!(starts[..4], ["orbit", "main (its default)", "From all projects", "customer-…-service"]);
        assert_eq!(starts[4..8], ["develop", "Set for customer-notifications-service", "Reset", "site"]);
        assert_eq!(starts[8..], ["Its folder is not there.", "engine", "main (its default)", "From all projects"]);
        page.showing = 2;
        for (name, next) in [("orbit", "Setup command"), ("site", "Its folder is not there."), ("engine", "Setup command")] {
            assert_eq!(after(&page, name)[0], next, "{name}");
        }
        let typed = |at: u16| page.fields.get(&Control::Setup(at)).map(|field| field.value.clone());
        assert_eq!((typed(0).as_deref(), typed(3).as_deref()), (Some("make 0"), Some("make 3")));
        page.showing = 5;
        assert_eq!(after(&page, "site")[..3], ["Its folder is not there.", "engine", "Moonship runs none of its own hooks or Git programs."]);
        assert_eq!(after(&page, "customer-notifications-service")[..3], ["You allowed its hooks and Git programs.", "Ask Again Before Running Them", "What Runs…"]);
        page.what_runs = Some(1);
        assert_eq!(after(&page, "Hide What Runs")[..3], ["core.hookspath", "core.hookspath = .husky", "site"]);
    }
}
