//! The Agents page as it is drawn, said and pressed: a sheet over the
//! dimmed window, its head with a tab for each computer, the accounts of
//! the chosen one on the left and what the chosen account is on the right.
use super::super::{
    card::{self, Paint, tint},
    marks,
    glyphs::Style,
    icons::Icon,
    new_tab::{self, Profile, Told, Tone},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::visible,
    theme::{Rgb, Theme},
};
use super::{Act, Agents, COPIED, COPIED_FOR, COPY, Control, End, FOLDER, MISSING, Pick, Section, UPDATE, UPDATING, effort_offers, has_login, limits, model_label, sign_ins};
use crate::agents::Agent;
use crate::usage::Problem;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::time::{Duration, Instant};

/// Sizes, in points, as the mock-up has them.
const WIDE: f64 = 900.;
/// What is said under a program's field.
const INSTALLED: &str = "Empty runs the one installed.";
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
const LIMIT: f64 = 30.;
const CONTROL: f64 = 28.;
const FIELD: f64 = 260.;
const RADIUS: f64 = 13.;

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
    AddAgent,
    AddOwn,
    AddSave,
    AddCancel,
    /// The Program row's Change…, a variable's chip and its ×, Add a
    /// variable, and Duplicate… at the foot.
    ChangeProgram,
    Chip(String),
    Unset(String),
    AddVariable,
    Duplicate(String),
    /// The form's agent, and whose sign-in it uses: `own` or a profile.
    FormAgent(Agent),
    FormSignIn(String),
    /// Choose… beside the folder of the form's sign-in: the system's panel.
    ChooseFolder,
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
            Spot::SignIn(_) => "sign-in",
            Spot::OwnLogin(_) => "own-login",
            Spot::SharedLogin(_) => "shared-login",
            Spot::Field(_) => "field",
            Spot::Select(_) => "select",
            Spot::Remove(_) => "remove",
            Spot::RemoveYes => "remove-yes",
            Spot::RemoveNo => "remove-no",
            Spot::AddAgent => "form-agent",
            Spot::AddOwn => "form-own",
            Spot::AddSave => "form-add",
            Spot::AddCancel => "form-cancel",
            Spot::ChangeProgram => "change-program",
            Spot::Chip(_) => "chip",
            Spot::Unset(_) => "unset",
            Spot::AddVariable => "add-variable",
            Spot::Duplicate(_) => "duplicate",
            Spot::FormAgent(_) => "new-agent",
            Spot::FormSignIn(_) => "new-sign-in",
            Spot::ChooseFolder => "choose-folder",
        }
    }

    /// Whether a press on it does something, for the pointer.
    fn pressable(&self) -> bool {
        !matches!(self, Spot::Field(_))
    }
}

pub enum Outcome {
    Stay,
    Close,
    Refresh,
    /// The list's ⋯, under it.
    More(Rect),
    /// The agents an account can be added for, under their select.
    Agents(Rect),
    /// The models of the chosen account, and its efforts.
    Models(Rect),
    Efforts(Rect),
    SignIn(usize, Box<Profile>),
    /// The system's panel, for the folder of the form's sign-in.
    ChooseFolder,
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
    Quiet,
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
    Select(Control, String, Option<Agent>),
    Check(bool, String),
    /// A variable by its name, its × apart; and a quiet "+ words" to press.
    Chip(String, bool),
    Cross(String),
    Plus(Spot, String),
    /// The form's agent with its tile, chosen or not; the ground of a
    /// segmented control, and one of its segments.
    AgentChip(Agent, bool),
    Ground,
    Segment(String, String, bool),
    Rule,
}

impl Part {
    fn spot(&self) -> Option<Spot> {
        match self {
            Part::Button(spot, ..) => Some(spot.clone()),
            Part::Field(control, _) => Some(Spot::Field(*control)),
            Part::Select(Control::Add, ..) => Some(Spot::AddAgent),
            Part::Select(control, ..) => Some(Spot::Select(*control)),
            Part::Check(..) => Some(Spot::AddOwn),
            Part::Chip(name, true) => Some(Spot::Chip(name.clone())),
            Part::Cross(name) => Some(Spot::Unset(name.clone())),
            Part::Plus(spot, _) => Some(spot.clone()),
            Part::AgentChip(agent, _) => Some(Spot::FormAgent(*agent)),
            Part::Segment(who, ..) => Some(Spot::FormSignIn(who.clone())),
            _ => None,
        }
    }
}

/// Where the parts of the page lie, in pixels.
pub struct Layout {
    pub sheet: Rect,
    head: Rect,
    title: Rect,
    /// The tabs' ground, and each tab.
    tabs_box: Option<Rect>,
    tabs: Vec<(usize, Rect)>,
    refresh: Rect,
    /// What "Checked" says, where there is room for it.
    checked: Option<String>,
    update_all: Option<(Rect, String)>,
    esc: Option<Rect>,
    body: Rect,
    /// The list's column, the part of it its rows scroll in, and how tall
    /// they all are.
    list: Rect,
    rows_view: Rect,
    rows: Vec<(Pick, Rect)>,
    /// The row of the profile the form makes, under its agent's last.
    making: Option<Rect>,
    rows_full: i32,
    add: Option<Rect>,
    more: Option<Rect>,
    /// The detail's column, the part of it that scrolls, its parts there,
    /// and its foot.
    detail: Rect,
    detail_view: Rect,
    parts: Vec<(Part, Rect)>,
    detail_full: i32,
    foot: Vec<(Part, Rect)>,
    /// For a computer of before profiles: its sentence, in the body.
    earlier: Option<Rect>,
    /// Only tiles in the list.
    tiles: bool,
    scale: f64,
}

impl Layout {
    /// What can be pressed, in the order Tab goes through the detail's.
    fn spots(&self, page: &Agents) -> Vec<(Spot, Rect)> {
        let mut spots: Vec<(Spot, Rect)> = self.tabs.iter().map(|&(at, r)| (Spot::Tab(at), r)).collect();
        spots.push((Spot::Refresh, self.refresh));
        if let Some((r, _)) = &self.update_all {
            spots.push((Spot::UpdateAll, *r));
        }
        for (pick, r) in &self.rows {
            if let Pick::Profile(id) = pick
                && let Some(sign_in) = self.row_sign_in(page, id, *r)
            {
                spots.push((Spot::RowSignIn(id.clone()), sign_in));
            }
            spots.push((Spot::Row(pick.clone()), *r));
        }
        if let Some(r) = self.add {
            spots.push((Spot::Add, r));
        }
        if let Some(r) = self.more {
            spots.push((Spot::More, r));
        }
        for (part, r) in self.parts.iter().chain(&self.foot) {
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
                _ if self.parts.iter().any(|(part, at)| at == r && part.spot().as_ref() == Some(spot)) => self.detail_view,
                _ => self.sheet,
            };
            r.contains(x, y) && view.contains(x, y)
        };
        let spots = self.spots(page);
        // A row's button before the row.
        spots.iter().find(|(spot, r)| !matches!(spot, Spot::Row(_)) && in_view(spot, r)).or_else(|| spots.iter().find(|(spot, r)| in_view(spot, r))).map(|(spot, _)| spot.clone())
    }

    fn rect(&self, page: &Agents, spot: &Spot) -> Option<Rect> {
        self.spots(page).into_iter().find(|(s, _)| s == spot).map(|(_, r)| r)
    }

    /// Where a row's Sign in… stands, where its account is signed out.
    fn row_sign_in(&self, page: &Agents, id: &str, r: Rect) -> Option<Rect> {
        // In a list narrowed, the row's name keeps the room: the detail
        // has the button.
        if self.tiles || self.list.width < self.px(LIST) || !matches!(page.reading(id), Some(Told::Problem(Problem::SignedOut))) {
            return None;
        }
        let (w, h) = (self.button_wide("Sign in…"), self.px(24.));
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

/// `path` as it fits in `room`: whole, or its last parts after "…/"; cut
/// only at its front, so that its last part, the program's or the
/// folder's name, stays.
fn fit_path(path: &str, style: Style, room: i32, scale: f64) -> String {
    if wide(style, path, scale) <= room {
        return path.to_owned();
    }
    let parts: Vec<&str> = path.split('/').collect();
    if let Some(short) = (1..parts.len()).map(|from| format!("…/{}", parts[from..].join("/"))).find(|short| wide(style, short, scale) <= room) {
        return short;
    }
    // Not even its name: as much of its end as fits.
    let chars: Vec<char> = path.chars().collect();
    (1..chars.len()).map(|from| format!("…{}", chars[from..].iter().collect::<String>())).find(|short| wide(style, short, scale) <= room).unwrap_or_else(|| "…".to_owned())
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

/// What a version shows at the top of the detail: the version, what is
/// said of it in its ink, and what can be done.
type Shown = (String, Option<(String, Ink)>, Option<(Spot, String)>);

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
        End::Missing => (String::new(), Some((MISSING.to_owned(), Ink::Tertiary)), None),
    }
}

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
    /// Update N agents is the one filled button in sight, but while the
    /// form, whose own main button is, stands open.
    fn update_look(&self) -> Look {
        if self.adding.is_some() { Look::Plain } else { Look::Primary }
    }

    /// The reading of an account of the chosen computer.
    fn reading(&self, id: &str) -> Option<Told> {
        self.section()?.connection.reading(id)
    }

    /// What a row says under its name: its plan, or how it signs in, and
    /// its version.
    fn second_line(&self, section: &Section, pick: &Pick) -> String {
        let profile = match pick {
            Pick::Missing(_) => return format!("Not installed on {}", section.place()),
            Pick::Profile(id) => section.profile(id),
        };
        let Some(profile) = profile else { return String::new() };
        let how = match section.connection.reading(&profile.id) {
            Some(Told::Left(usage, _)) if usage.windows.is_empty() => "Its own key".to_owned(),
            Some(Told::Left(usage, _)) => usage.plan.clone(),
            Some(Told::Problem(Problem::SignedOut)) => "Not signed in".to_owned(),
            Some(Told::Problem(Problem::Unsupported)) => "Its own key".to_owned(),
            _ => String::new(),
        };
        let version = section.end(profile).words();
        [how, version].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
    }

    /// A row's second line, then in fewer words for where the whole has
    /// no room: the version alone, then the installed one alone, as the
    /// row's dot tells there is a newer.
    fn second_lines(&self, section: &Section, pick: &Pick) -> Vec<String> {
        let mut lines = vec![self.second_line(section, pick)];
        match pick {
            Pick::Missing(_) => lines.push("Not installed".to_owned()),
            Pick::Profile(id) => {
                let Some(profile) = section.profile(id) else { return lines };
                let end = section.end(profile);
                let version = end.words();
                if !version.is_empty() {
                    lines.push(version);
                }
                if let End::Behind { installed, .. } = end {
                    lines.push(installed);
                }
            }
        }
        lines
    }

    /// What stands at a row's end: what is left of the window its computer
    /// shows, in its tone; the track alone while it is asked.
    fn row_left(&self, section: &Section, id: &str) -> Option<(f32, Tone)> {
        let told = section.connection.reading(id)?;
        let window = new_tab::shown_window(&told)?;
        Some(new_tab::left_of(window))
    }

    /// Whether a row's agent can be brought up to date.
    fn row_behind(section: &Section, profile: &Profile) -> bool {
        matches!(section.end(profile), End::Behind { .. })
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
        let sheet = Rect { x, y, width, height };
        let mut head = Rect { height: px(HEAD), ..sheet };
        let section = self.section();
        let count = self.sections.len();
        // The head, from its end back: esc, Update N agents, Checked.
        let mid = |high: f64| head.y + (head.height - px(high)) / 2;
        let mut end = sheet.x + sheet.width - px(18.);
        let esc_w = wide(Style::Age, "esc", scale) + px(10.);
        let esc = (sheet.width >= px(420.)).then(|| {
            let r = Rect { x: end - esc_w, y: mid(18.), width: esc_w, height: px(18.) };
            end = r.x - px(12.);
            r
        });
        let updatable = section.map(Section::updatable).unwrap_or_default();
        let update_all = (!updatable.is_empty()).then(|| {
            let words = super::update_all_words(updatable.len());
            let r = Rect { x: end - wide(Style::Tab, &words, scale) - px(22.), y: mid(CONTROL), width: wide(Style::Tab, &words, scale) + px(22.), height: px(CONTROL) };
            end = r.x - px(12.);
            (r, words)
        });
        let words = section.and_then(Section::checked).map(|read| super::checked_words(read, limits::now()));
        let title_w = wide(Style::Dialog, "Agents", scale);
        let title = Rect { x: sheet.x + px(20.), y: head.y + px(12.), width: title_w, height: px(HEAD - 24.) };
        let tabs_x = title.x + title_w + px(18.);
        let tab_words: Vec<i32> = self.sections.iter().map(|s| wide(Style::Message, &s.title, scale) + px(20.)).collect();
        let tabs_need: i32 = if count > 1 { tab_words.iter().sum::<i32>() + px(4.) } else { 0 };
        let quiet = |words: &Option<String>| px(14. + 22.) + words.as_ref().map_or(0, |words| px(7.) + wide(Style::Entry, words, scale));
        let mut checked = words.clone();
        if end - quiet(&checked) - px(12.) < tabs_x + tabs_need {
            checked = None;
        }
        let refresh_w = quiet(&checked);
        let refresh = Rect { x: end - refresh_w, y: mid(CONTROL), width: refresh_w, height: px(CONTROL) };
        let tabs_room = refresh.x - px(12.) - tabs_x;
        let (mut tabs_box, mut tabs) = (None, Vec::new());
        if count > 1 {
            // Squeezed, then on a line of their own under the head's.
            let (line_x, line_y, room) = if tabs_room >= px(44.) * count as i32 + px(4.) { (tabs_x, mid(28.), tabs_room) } else {
                head.height += px(36.);
                (sheet.x + px(20.), head.y + px(HEAD) - px(4.), sheet.width - px(40.))
            };
            let share = if tabs_need <= room { None } else { Some((room - px(4.)) / count as i32) };
            let mut tx = line_x + px(2.);
            for (at, natural) in tab_words.iter().enumerate() {
                let width = share.map_or(*natural, |share| share.min(*natural));
                tabs.push((at, Rect { x: tx, y: line_y + px(2.), width, height: px(24.) }));
                tx += width;
            }
            tabs_box = Some(Rect { x: line_x, y: line_y, width: tx + px(2.) - line_x, height: px(28.) });
        }
        let body = Rect { x: sheet.x, y: head.y + head.height + px(1.), width: sheet.width, height: (sheet.y + sheet.height - head.y - head.height - px(1.)).max(0) };
        let tiles = width < px(LEAST);
        let list_w = if tiles { px(LIST_TILES) } else { (width - px(480.)).clamp(px(LIST_LEAST), px(LIST)) };
        let mut layout = Layout {
            sheet,
            head,
            title,
            tabs_box,
            tabs,
            refresh,
            checked,
            update_all,
            esc,
            body,
            list: Rect { width: list_w, ..body },
            rows_view: Rect::default(),
            rows: Vec::new(),
            making: None,
            rows_full: 0,
            add: None,
            more: None,
            detail: Rect { x: body.x + list_w + px(1.), width: body.width - list_w - px(1.), ..body },
            detail_view: Rect::default(),
            parts: Vec::new(),
            detail_full: 0,
            foot: Vec::new(),
            earlier: None,
            tiles,
            scale,
        };
        let Some(section) = section else { return layout };
        if section.profiles.is_none() {
            layout.earlier = Some(Rect { x: body.x + px(22.), y: body.y + px(18.), width: body.width - px(44.), height: px(20.) });
            layout.list = Rect { width: 0, ..body };
            layout.detail = body;
            return layout;
        }
        // The list: its rows from the top, Add an account and ⋯ at its foot.
        let list = layout.list;
        let foot_y = list.y + list.height - px(8.) - px(32.);
        if section.no_agent().is_none() && !section.installed().is_empty() {
            let more = !section.file.is_empty() && !tiles;
            let add_w = if tiles { list.width - px(16.) } else { list.width - px(16.) - if more { px(34.) } else { 0 } };
            layout.add = Some(Rect { x: list.x + px(8.), y: foot_y, width: add_w, height: px(32.) });
            if more {
                layout.more = Some(Rect { x: list.x + list.width - px(8.) - px(30.), y: foot_y + px(1.), width: px(30.), height: px(30.) });
            }
        } else if !section.file.is_empty() && !tiles {
            layout.more = Some(Rect { x: list.x + list.width - px(8.) - px(30.), y: foot_y + px(1.), width: px(30.), height: px(30.) });
        }
        layout.rows_view = Rect { x: list.x, y: list.y + px(8.), width: list.width, height: (foot_y - px(4.) - list.y - px(8.)).max(0) };
        let mut ry = layout.rows_view.y - (self.list_top * scale).round() as i32;
        let rows = self.rows();
        // The profile the form makes stands under its agent's last.
        let making = self.adding.as_ref().filter(|_| section.setup).map(|adding| {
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
        let (parts, full) = self.detail_parts(section, Rect { y: top, ..inner }, scale);
        layout.parts = parts;
        layout.detail_full = full;
        layout
    }

    /// The variables of `names` in the row `row` (where the value of a row
    /// goes) and those under it: each a chip with its name, and with an ×
    /// where they can be changed, then Add a variable; and the variable being
    /// given a value, its name or a field for one, and a field for the value,
    /// which is never shown again.
    fn variable_rows(&self, parts: &mut Vec<(Part, Rect)>, y: &mut i32, row: Rect, names: &[String], editable: bool, scale: f64) {
        let px = |n: f64| (n * scale).round() as i32;
        let (high, gap) = (px(24.), px(6.));
        let (mut x, mut line_y) = (row.x, row.y + (row.height - high) / 2);
        let mut flow = |y: &mut i32, w: i32| -> Rect {
            if x > row.x && x + w > row.x + row.width {
                x = row.x;
                line_y += high + gap;
                *y += high + gap;
            }
            let at = Rect { x, y: line_y, width: w.min(row.width), height: high };
            x += w + gap;
            at
        };
        for name in names {
            let name_w = wide(Style::Code, name, scale);
            let w = px(9.) + name_w + if editable { px(7. + 9. + 8.) } else { px(9.) };
            let chip = flow(y, w);
            if editable {
                parts.push((Part::Cross(name.clone()), Rect { x: chip.x + chip.width - px(22.), width: px(22.), ..chip }));
            }
            parts.push((Part::Chip(name.clone(), editable), chip));
        }
        if editable && self.variable.is_none() {
            let words = "Add a variable";
            let w = px(13. + 5.) + wide(Style::Entry, words, scale) + px(4.);
            let at = flow(y, w);
            parts.push((Part::Plus(Spot::AddVariable, words.to_owned()), at));
        }
        if let Some(variable) = &self.variable {
            let at = Rect { x: row.x, y: *y + (px(SET) - px(CONTROL)) / 2, width: row.width, height: px(CONTROL) };
            *y += px(SET);
            let value_x = match &variable.named {
                Some(name) => {
                    let w = (wide(Style::Code, name, scale) + px(18.)).min(row.width / 2);
                    parts.push((Part::Chip(name.clone(), false), Rect { width: w, y: at.y + (at.height - high) / 2, height: high, ..at }));
                    at.x + w + px(8.)
                }
                None => {
                    let w = px(150.).min(row.width / 2);
                    parts.push((Part::Field(Control::VariableName, "NAME".into()), Rect { width: w, ..at }));
                    at.x + w + px(8.)
                }
            };
            parts.push((Part::Field(Control::Variable, "value".into()), Rect { x: value_x, width: (at.x + at.width - value_x).max(0), ..at }));
        }
    }

    /// The detail's foot: over a rule, Duplicate… at the left, where its
    /// computer makes one like another, and Remove this profile at the
    /// right, for all but the agent's own.
    fn detail_foot(&self, section: &Section, r: Rect, scale: f64) -> Vec<(Part, Rect)> {
        let px = |n: f64| (n * scale).round() as i32;
        // The form's: where it is kept, Cancel, and the one main button.
        if let Some(adding) = self.adding.as_ref().filter(|_| section.setup) {
            let line = Rect { y: r.y + px(10.), height: px(CONTROL), ..r };
            let main = if adding.own && has_login(adding.agent) { "Add and sign in…" } else { "Add profile" };
            let (main_w, cancel_w) = (wide(Style::Tab, main, scale) + px(28.), wide(Style::Entry, "Cancel", scale) + px(22.));
            let main_at = Rect { x: line.x + line.width - main_w, width: main_w, ..line };
            let cancel_at = Rect { x: main_at.x - px(8.) - cancel_w, width: cancel_w, ..line };
            let room = (cancel_at.x - px(12.) - line.x).max(0);
            // Where the whole sentence does not fit, its first words.
            let words = match adding.asked {
                true => "Esc again leaves it, and what was typed.".to_owned(),
                false => [format!("Kept on {}: every window and phone starts it the same.", section.place()), format!("Kept on {}.", section.place())]
                    .into_iter()
                    .find(|words| wide(Style::Message, words, scale) <= room)
                    .unwrap_or_default(),
            };
            let ink = if adding.asked { Ink::Secondary } else { Ink::Tertiary };
            return vec![
                (Part::Rule, Rect { height: px(1.).max(1), ..r }),
                (Part::Words(words, ink, Style::Message), Rect { width: room, ..line }),
                (Part::Button(Spot::AddCancel, "Cancel".to_owned(), Look::Plain), cancel_at),
                (Part::Button(Spot::AddSave, main.to_owned(), Look::Primary), main_at),
            ];
        }
        let Some(profile) = self.chosen_profile().filter(|_| self.adding.is_none() && self.removing.is_none()) else { return Vec::new() };
        let own = !profile.id.contains('@');
        if own && !section.setup {
            return Vec::new();
        }
        let mut parts = vec![(Part::Rule, Rect { height: px(1.).max(1), ..r })];
        let line = Rect { y: r.y + px(10.), height: px(CONTROL), ..r };
        if section.setup {
            let words = "Duplicate…";
            let w = wide(Style::Entry, words, scale) + px(22.);
            parts.push((Part::Button(Spot::Duplicate(profile.id.clone()), words.to_owned(), Look::Quiet), Rect { x: line.x - px(11.), width: w, ..line }));
        }
        if !own {
            let words = "Remove this profile";
            let w = wide(Style::Entry, words, scale) + px(22.);
            parts.push((Part::Button(Spot::Remove(profile.id.clone()), words.to_owned(), Look::Quiet), Rect { x: line.x + line.width - w, width: w, ..line }));
        }
        parts
    }

    /// The parts of the detail from the top of `r`, and how tall they are.
    fn detail_parts(&self, section: &Section, r: Rect, scale: f64) -> (Vec<(Part, Rect)>, i32) {
        let px = |n: f64| (n * scale).round() as i32;
        let mut parts: Vec<(Part, Rect)> = Vec::new();
        let mut y = r.y;
        // 140 points, as the mock-up's; where a quarter of the detail is
        // less, as wide as its widest label while that is under a third.
        let quarter = f64::from(r.width) / scale * 0.25;
        let label_w = if quarter >= 140. {
            px(140.)
        } else {
            let widest = ["Name", "Sign-in", "Program", "Model and effort", "Arguments", "Environment", "Agent"].iter().map(|label| wide(Style::Quiet, label, scale)).max().unwrap_or(0);
            (widest + px(4.)).max(px(quarter.max(80.))).min(px((quarter * 4. / 3.).max(80.)))
        };
        let value_x = r.x + label_w + px(12.);
        let value_w = (r.x + r.width - value_x).max(0);
        // A row of the account's settings: its label, and where its value
        // goes.
        let set = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, label: &str| -> Rect {
            let row = Rect { x: r.x, y: *y, width: r.width, height: px(SET) };
            if !label.is_empty() {
                parts.push((Part::Label(label.to_owned()), Rect { width: label_w, ..row }));
            }
            *y += px(SET);
            Rect { x: value_x, width: value_w, ..row }
        };
        let caption = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, words: String| {
            *y += px(16.);
            parts.push((Part::Caption(words), Rect { x: r.x, y: *y, width: r.width, height: px(14.) }));
            *y += px(14. + 4.);
        };
        let line = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, x: i32, words: String, ink: Ink| {
            parts.push((Part::Words(words, ink, Style::Message), Rect { x, y: *y, width: r.x + r.width - x, height: px(18.) }));
            *y += px(20.);
        };
        let centred = |row: Rect, w: i32, high: f64| Rect { x: row.x, y: row.y + (row.height - px(high)) / 2, width: w, height: px(high) };
        let button_w = |words: &str| wide(Style::Entry, words, scale) + px(22.);
        let top = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, agent: Option<Agent>, dim: bool, name: String, account: String, right: i32| {
            parts.push((Part::Tile(agent, dim), Rect { x: r.x, y: *y, width: px(TILE), height: px(TILE) }));
            let x = r.x + px(TILE + 12.);
            parts.push((Part::Name(name, account), Rect { x, y: *y, width: (right - px(12.) - x).max(0), height: px(TILE) }));
            *y += px(TILE + 6.);
        };
        if let Some(adding) = self.adding.as_ref().filter(|_| section.setup) {
            top(&mut parts, &mut y, Some(adding.agent), false, "New profile".to_owned(), format!("on {}", section.place()), r.x + r.width);
            let refusal = self.form_refusal();
            let said = |control: Control| refusal.as_ref().filter(|(at, _)| *at == control).map(|(_, why)| section.said(why));
            // The quiet sentence under a field, on as many lines as it
            // needs up to two; a refusal of that field takes its lines while
            // it stands, so that no row moves.
            let note = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, words: &str, refused: Option<String>| {
                let lines = lines_of(words, Style::Note, value_w, 2, scale);
                let shown = match &refused {
                    Some(why) => lines_of(why, Style::Note, value_w, lines.len(), scale).into_iter().map(|line| (line, Ink::Blocked)).collect::<Vec<_>>(),
                    None => lines.iter().map(|line| (line.clone(), Ink::Tertiary)).collect(),
                };
                for (at, (line, ink)) in shown.into_iter().enumerate() {
                    parts.push((Part::Words(line, ink, Style::Note), Rect { x: value_x, y: *y - px(6.) + px(16.) * at as i32, width: value_w, height: px(16.) }));
                }
                *y += px(12.) + px(16.) * (lines.len() as i32 - 1).max(0);
            };
            // Where a field has no sentence under it, its refusal stands
            // beside it, in the row.
            let beside = |parts: &mut Vec<(Part, Rect)>, row: Rect, after: i32, why: String| {
                let x = after + px(12.);
                parts.push((Part::Words(why, Ink::Blocked, Style::Note), Rect { x, width: (row.x + row.width - x).max(0), ..row }));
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
                beside(&mut parts, row, field.x + field.width, why);
            }
            let profiles = section.profiles.as_deref().unwrap_or_default();
            let own = has_login(adding.agent);
            let mut entries = sign_ins(profiles, adding.agent);
            if own {
                entries.push(("own".to_owned(), "Its own".to_owned()));
                entries.push((FOLDER.to_owned(), "A folder…".to_owned()));
            }
            let row = set(&mut parts, &mut y, "Sign-in");
            // Each as wide as its words and 20 points; where they do not
            // all fit, the room between the words shrinks, to 8 points,
            // then all of them alike.
            let texts: Vec<i32> = entries.iter().map(|(_, words)| wide(Style::Entry, words, scale)).collect();
            let inner = (row.width - px(4.)).max(0);
            let count = (texts.len() as i32).max(1);
            let pad = ((inner - texts.iter().sum::<i32>()) / count).clamp(px(8.), px(20.));
            let natural = texts.iter().sum::<i32>() + pad * count;
            let widths: Vec<i32> = texts.iter().map(|text| if natural <= inner { text + pad } else { (text + pad) * inner / natural.max(1) }).collect();
            let ground = centred(row, widths.iter().sum::<i32>() + px(4.), 28.);
            parts.push((Part::Ground, ground));
            let mut sx = ground.x + px(2.);
            let mut widths = widths.into_iter();
            for (who, words) in &entries {
                let on = match who.as_str() {
                    "own" => adding.own,
                    FOLDER => adding.folder,
                    _ => !adding.own && !adding.folder && *who == adding.sign_in,
                };
                let w = widths.next().unwrap_or_default();
                parts.push((Part::Segment(who.clone(), words.clone(), on), Rect { x: sx, y: ground.y + px(2.), width: w, height: px(24.) }));
                sx += w;
            }
            let owner = |id: &str| profiles.iter().find(|profile| profile.id == id).map(|profile| if profile.name.is_empty() { profile.agent.title().to_owned() } else { profile.name.clone() });
            let sentence = match (own, adding.own, adding.folder) {
                (true, _, true) => "Signs in with what that folder holds.".to_owned(),
                (true, true, _) => format!("Signs in apart, in {}.", Agents::proposed(adding)),
                (true, false, _) => format!("Uses the plan {} is signed in to.", owner(&adding.sign_in).unwrap_or_else(|| adding.agent.title().to_owned())),
                (false, ..) => format!("{} signs in with a key of its own: give it under Environment.", adding.agent.title()),
            };
            // The folder, under the control: typed, or on this computer
            // chosen in the system's panel.
            if own && adding.folder {
                let row = set(&mut parts, &mut y, "");
                let whole = centred(row, row.width, CONTROL);
                let choose = (!section.connection.remote()).then(|| button_w("Choose…"));
                let field = Rect { width: whole.width - choose.map_or(0, |w| w + px(8.)), ..whole };
                parts.push((Part::Field(Control::NewHome, "~/.claude-work".into()), field));
                if let Some(w) = choose {
                    parts.push((Part::Button(Spot::ChooseFolder, "Choose…".to_owned(), Look::Plain), Rect { x: whole.x + whole.width - w, width: w, ..whole }));
                }
            }
            note(&mut parts, &mut y, &sentence, said(Control::Home).or_else(|| said(Control::NewHome)));
            // Its program: empty for the one installed, whose path is its
            // placeholder.
            let installed = profiles
                .iter()
                .filter(|profile| profile.agent == adding.agent && profile.program.is_empty())
                .find_map(|profile| section.connection.version(&profile.id).map(|told| told.program).filter(|program| !program.is_empty()))
                .unwrap_or_default();
            let row = set(&mut parts, &mut y, "Program");
            let field = centred(row, row.width, CONTROL);
            parts.push((Part::Field(Control::NewProgram, fit_path(&section.shown(&installed), Style::Mono, field.width - px(20.), scale)), field));
            note(&mut parts, &mut y, INSTALLED, said(Control::NewProgram));
            // What it starts with, by the picker's rules.
            caption(&mut parts, &mut y, "Starts with".to_owned());
            let row = set(&mut parts, &mut y, "Model and effort");
            let models = section.connection.models(adding.agent.name());
            let listed = models.as_deref().map(Vec::as_slice);
            let model = model_label(listed, &adding.model);
            let model_w = (wide(Style::Quiet, &model, scale) + px(10. + 9. + 8. + 10.)).min(row.width);
            let model_at = centred(row, model_w, CONTROL);
            parts.push((Part::Select(Control::NewModel, model, None), model_at));
            let mut after = model_at.x + model_w;
            let efforts = effort_offers(adding.agent, listed, &adding.model, &adding.effort);
            if efforts.len() > 1 {
                let effort = efforts.iter().find(|(_, holds, _)| *holds).map_or_else(|| "Default".to_owned(), |(label, ..)| label.clone());
                let effort_w = wide(Style::Quiet, &effort, scale) + px(10. + 9. + 8. + 10.);
                parts.push((Part::Select(Control::NewEffort, effort, None), Rect { x: model_at.x + model_w + px(8.), width: effort_w, ..model_at }));
                after += px(8.) + effort_w;
            }
            if let Some(why) = said(Control::NewModel).or_else(|| said(Control::NewEffort)) {
                beside(&mut parts, row, after, why);
            }
            let row = set(&mut parts, &mut y, "Arguments");
            let example = match adding.agent {
                Agent::Claude => "e.g. --chrome",
                Agent::Codex => "e.g. --search",
                _ => "",
            };
            parts.push((Part::Field(Control::NewArguments, example.into()), centred(row, row.width, CONTROL)));
            note(&mut parts, &mut y, "Added to every start of this profile.", said(Control::NewArguments));
            let row = set(&mut parts, &mut y, "Environment");
            self.variable_rows(&mut parts, &mut y, row, &adding.variables(), true, scale);
            note(&mut parts, &mut y, &format!("Set for every start of this profile. A value is kept on {} and not shown again.", section.place()), said(Control::Variable));
            return (parts, y - r.y);
        }
        if let Some(adding) = &self.adding {
            top(&mut parts, &mut y, Some(adding.agent), false, "New profile".to_owned(), if self.sections.len() > 1 { format!("on {}", section.place()) } else { String::new() }, r.x + r.width);
            y += px(10.);
            let row = set(&mut parts, &mut y, "Agent");
            let words = adding.agent.title().to_owned();
            parts.push((Part::Select(Control::Add, words.clone(), Some(adding.agent)), centred(row, wide(Style::Quiet, &words, scale) + px(16. + 8. + 10. + 8. + 10. + 9.), CONTROL)));
            let row = set(&mut parts, &mut y, "Name");
            parts.push((Part::Field(Control::Add, "Work".into()), centred(row, row.width.min(px(FIELD)), CONTROL)));
            if has_login(adding.agent) {
                let row = set(&mut parts, &mut y, "Sign-in");
                parts.push((Part::Check(adding.own, "Its own sign-in".to_owned()), centred(row, wide(Style::Quiet, "Its own sign-in", scale) + px(28.), 24.)));
                let note = match adding.own {
                    true => Self::proposed(adding),
                    false => format!("The same as {}", adding.agent.title()),
                };
                parts.push((Part::Words(note, Ink::Tertiary, Style::Note), Rect { x: value_x, y: y - px(8.), width: value_w, height: px(16.) }));
                y += px(10.);
            }
            if let Some(why) = self.add_refused() {
                y += px(4.);
                line(&mut parts, &mut y, value_x, why.to_owned(), Ink::Blocked);
            }
            y += px(12.);
            let (add_w, cancel_w) = (wide(Style::Tab, "Add", scale) + px(28.), button_w("Cancel"));
            let add = Rect { x: r.x + r.width - add_w, y, width: add_w, height: px(CONTROL) };
            parts.push((Part::Button(Spot::AddCancel, "Cancel".to_owned(), Look::Plain), Rect { x: add.x - px(8.) - cancel_w, width: cancel_w, ..add }));
            parts.push((Part::Button(Spot::AddSave, "Add".to_owned(), Look::Primary), add));
            y += px(CONTROL);
            // What a computer of before cannot be told here.
            if section.profiles.is_some() {
                y += px(14.);
                let note = format!("{} runs an older Moonship · update it to set a program, arguments and variables here", section.place());
                parts.push((Part::Words(note, Ink::Tertiary, Style::Note), Rect { x: r.x, y, width: r.width, height: px(16.) }));
                y += px(16.);
            }
            return (parts, y - r.y);
        }
        if let Some(none) = section.no_agent() {
            line(&mut parts, &mut y, r.x, none, Ink::Secondary);
            for problem in &section.problems {
                line(&mut parts, &mut y, r.x, problem.clone(), Ink::Blocked);
            }
            return (parts, y - r.y);
        }
        let profile = match &self.chosen {
            Some(Pick::Missing(agent)) => {
                let state = Rect { x: r.x + r.width - wide(Style::Entry, MISSING, scale), y, width: wide(Style::Entry, MISSING, scale), height: px(TILE) };
                parts.push((Part::State(MISSING.to_owned(), Ink::Tertiary), state));
                top(&mut parts, &mut y, Some(*agent), true, agent.title().to_owned(), String::new(), state.x);
                y += px(10.);
                line(&mut parts, &mut y, r.x, format!("{} is not installed on {}.", agent.title(), section.place()), Ink::Secondary);
                return (parts, y - r.y);
            }
            Some(Pick::Profile(id)) => section.profile(id).cloned(),
            None => None,
        };
        let Some(profile) = profile else { return (parts, 0) };
        let own = !profile.id.contains('@');
        // The top: its tile and name, and at the end its version.
        let (version, state, act) = if self.removing.is_some() { (String::new(), None, None) } else { version_parts(section, &profile) };
        let act = act.map(|(spot, words)| {
            let words = if matches!(spot, Spot::Copy(_)) && self.was_copied(&spot) { COPIED.to_owned() } else { words };
            (spot, words)
        });
        let act_w = act.as_ref().map_or(0, |(_, words)| button_w(words) + px(10.));
        let mut state_w = state.as_ref().map_or(0, |(words, _)| wide(Style::Entry, words, scale) + px(10.));
        let mut version_w = if version.is_empty() { 0 } else { wide(Style::Entry, &version, scale) };
        // Where even a line of their own has no room for both, the version
        // as the list says it, `2.1.352 → 2.1.360`.
        let (mut version, mut state) = (version, state);
        if act_w + state_w + version_w > r.width - px(TILE + 12.) && matches!(section.end(&profile), End::Behind { .. }) {
            version = section.end(&profile).words();
            version_w = wide(Style::Entry, &version, scale);
            state = None;
            state_w = 0;
        }
        // Beside the name where the name keeps 90 points; else on a line of
        // their own under it, whole.
        let after = r.x + px(TILE + 12.);
        let wrap = after + px(90.) + act_w + state_w + version_w > r.x + r.width;
        let (line_y, line_h) = if wrap { (y + px(TILE + 6.), px(CONTROL)) } else { (y, px(TILE)) };
        let mut right = r.x + r.width;
        if let Some((spot, words)) = act {
            let w = (act_w - px(10.)).min((right - after).max(0));
            parts.push((Part::Button(spot, words, Look::Plain), Rect { x: right - w, y: line_y + (line_h - px(CONTROL)) / 2, width: w, height: px(CONTROL) }));
            right -= w + px(10.);
        }
        let least = if wrap { r.x } else { after };
        if let Some((words, ink)) = state {
            let w = state_w - px(10.);
            if right - w >= least {
                parts.push((Part::State(words, ink), Rect { x: right - w, y: line_y, width: w, height: line_h }));
                right -= w + px(10.);
            }
        }
        if !version.is_empty() && right - version_w >= least {
            parts.push((Part::Version(version), Rect { x: right - version_w, y: line_y, width: version_w, height: line_h }));
            right -= version_w;
        }
        top(&mut parts, &mut y, Some(profile.agent), false, profile.agent.title().to_owned(), profile.name.clone(), if wrap { r.x + r.width } else { right });
        if wrap {
            y += px(CONTROL + 6.);
        }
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
            return (parts, y - r.y);
        }
        // What its plan has left, or why that is not shown.
        let told = section.connection.reading(&profile.id);
        let plan = match &told {
            Some(Told::Left(usage, _)) if !usage.windows.is_empty() && !usage.plan.is_empty() => format!("Limits · {} plan", usage.plan),
            _ => "Limits".to_owned(),
        };
        caption(&mut parts, &mut y, plan);
        let sign_in = |parts: &mut Vec<(Part, Rect)>, y: &mut i32, words: String| {
            let row = Rect { x: r.x, y: *y, width: r.width, height: px(LIMIT) };
            let w = button_w("Sign in…");
            parts.push((Part::Words(words, Ink::Secondary, Style::Entry), Rect { width: r.width - w - px(12.), ..row }));
            parts.push((Part::Button(Spot::SignIn(profile.id.clone()), "Sign in…".to_owned(), Look::Plain), Rect { x: r.x + r.width - w, y: row.y + (row.height - px(CONTROL)) / 2, width: w, height: px(CONTROL) }));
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
        // The profile: its name, how it signs in and what it runs.
        caption(&mut parts, &mut y, "Profile".to_owned());
        if !own {
            let row = set(&mut parts, &mut y, "Name");
            let field = centred(row, row.width.min(px(FIELD)), CONTROL);
            parts.push((Part::Field(Control::Name, "Work".into()), field));
            // Beside it, as no sentence stands under it.
            if let Some(why) = self.refusal(Control::Name) {
                let x = field.x + field.width + px(12.);
                parts.push((Part::Words(section.said(why), Ink::Blocked, Style::Note), Rect { x, width: (row.x + row.width - x).max(0), ..row }));
            }
        }
        let title = profile.agent.title();
        // The sign-in it would otherwise share is that of the agent's own
        // account, by its name where it has one.
        let usual = section.profile(profile.agent.name()).filter(|usual| usual.id != profile.id && !usual.name.is_empty()).map_or(title, |usual| usual.name.as_str());
        // A folder that is another profile's is that one's sign-in.
        let whose = section.profile(&profile.sign_in).filter(|first| first.id != profile.id).map(|first| if first.name.is_empty() { first.agent.title() } else { first.name.as_str() });
        let (words, short) = match (has_login(profile.agent), profile.home.is_empty(), own) {
            (true, false, _) if let Some(whose) = whose => (format!("The same as {whose}"), "Shared"),
            (true, false, _) => (format!("Its own, kept apart from {usual}"), "Its own"),
            (true, true, false) => (format!("The same as {usual}"), "Shared"),
            _ => (format!("As {title} signs in by itself"), "By itself"),
        };
        // The sentence, and under it the folder of its own sign-in; at the
        // right, one under the other and as wide, Sign in again… and the
        // way to its own sign-in or back to the usual one.
        let row = set(&mut parts, &mut y, "Sign-in");
        // Where its limits already ask it to sign in, that is the one way.
        let offered = parts.iter().any(|(part, _)| matches!(part, Part::Button(Spot::SignIn(_), ..)));
        let again = (!offered).then_some("Sign in again…");
        // As the computer holds it: a change on its way shows when it is
        // answered.
        let home = profile.home.clone();
        let second = has_login(profile.agent).then(|| match home.is_empty() {
            true => (Spot::OwnLogin(profile.id.clone()), "Give it its own…".to_owned()),
            false => (Spot::SharedLogin(profile.id.clone()), format!("Use {usual}'s")),
        });
        let column = again.map_or(0, button_w).max(second.as_ref().map_or(0, |(_, words)| button_w(words))).min((r.width - label_w - px(12.)).max(0));
        let right = r.x + r.width - column;
        let button_at = |row: Rect| Rect { x: right, y: row.y + (row.height - px(CONTROL)) / 2, width: column, height: px(CONTROL) };
        let mut end = r.x + r.width;
        if let Some(again) = again {
            parts.push((Part::Button(Spot::SignIn(profile.id.clone()), again.to_owned(), Look::Plain), button_at(row)));
            end = right - px(12.);
        }
        // Where the sentence has no room, its first words.
        let room = (end - row.x).max(0);
        let words = if wide(Style::Quiet, &words, scale) > room { short.to_owned() } else { words };
        parts.push((Part::Words(words, Ink::Label, Style::Quiet), Rect { width: room, ..row }));
        if let Some((spot, button)) = second {
            let row = set(&mut parts, &mut y, "");
            parts.push((Part::Button(spot, button, Look::Plain), button_at(row)));
            // Quietly, who is signed in, as the agent's program told it
            // with its reading, then the folder.
            let mut x = row.x;
            let end = right - px(12.);
            // The folder's own name stays: the address is cut first.
            let folder = section.shown(&home);
            let least = match folder.rsplit('/').next().filter(|_| !home.is_empty()) {
                Some(name) => wide(Style::Code, &format!("…/{name}"), scale) + px(6.),
                None => 0,
            };
            if let Some(who) = section.connection.account(&profile.id).filter(|who| !who.is_empty()) {
                let words = if home.is_empty() { who } else { format!("{who} ·") };
                let w = wide(Style::Message, &words, scale).min((end - x - least).max(0));
                parts.push((Part::Words(words, Ink::Tertiary, Style::Message), Rect { x, width: w, ..row }));
                x += w + px(6.);
            }
            if !home.is_empty() {
                let room = (end - x).max(0);
                parts.push((Part::Words(fit_path(&folder, Style::Code, room, scale), Ink::Tertiary, Style::Code), Rect { x, width: room, ..row }));
            }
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
            let field = centred(row, row.width, CONTROL);
            parts.push((Part::Field(Control::Program, fit_path(&section.shown(&installed), Style::Mono, field.width - px(20.), scale)), field));
            // A refusal takes the sentence's line.
            let (words, ink) = match self.refusal(Control::Program) {
                Some(why) => (section.said(why), Ink::Blocked),
                None => (INSTALLED.to_owned(), Ink::Tertiary),
            };
            parts.push((Part::Words(words, ink, Style::Note), Rect { x: value_x, y: y - px(6.), width: value_w, height: px(16.) }));
            y += px(12.);
        } else {
            let mut end = row.x + row.width;
            if section.setup {
                let w = button_w("Change…");
                parts.push((Part::Button(Spot::ChangeProgram, "Change…".to_owned(), Look::Plain), Rect { x: end - w, ..centred(row, w, CONTROL) }));
                end -= w + px(10.);
            }
            let path = section.shown(if profile.program.is_empty() { &installed } else { &profile.program });
            let how = match (&told, profile.program.is_empty()) {
                (Some(told), true) => method_words(&told.method),
                (_, false) => "its own",
                _ => "",
            };
            let room = (end - row.x).max(0);
            let how_w = if how.is_empty() { 0 } else { wide(Style::Message, how, scale) + px(12.) };
            if path.is_empty() {
                parts.push((Part::Words("As it is installed".to_owned(), Ink::Secondary, Style::Quiet), Rect { width: room, ..row }));
            } else if room - how_w >= px(90.) {
                // How it was installed at the right, beside Change….
                let path = fit_path(&path, Style::Mono, room - how_w, scale);
                let path_w = wide(Style::Mono, &path, scale).min(room - how_w);
                parts.push((Part::Words(path, Ink::Label, Style::Mono), Rect { width: path_w, ..row }));
                if !how.is_empty() {
                    parts.push((Part::Words(how.to_owned(), Ink::Tertiary, Style::Message), Rect { x: end - (how_w - px(12.)), width: how_w - px(12.), ..row }));
                }
            } else {
                parts.push((Part::Words(fit_path(&path, Style::Mono, room, scale), Ink::Label, Style::Mono), Rect { width: room, ..row }));
            }
        }
        // What it starts with.
        caption(&mut parts, &mut y, "Starts with".to_owned());
        let models = section.connection.models(profile.agent.name());
        let listed = models.as_deref().map(Vec::as_slice);
        let row = set(&mut parts, &mut y, "Model and effort");
        let model = self.on_its_way(Control::Model).map_or_else(|| model_label(listed, &profile.model), str::to_owned);
        let select_w = |words: &str| wide(Style::Quiet, words, scale) + px(10. + 8. + 10. + 9.);
        let m = centred(row, select_w(&model).min(row.width), CONTROL);
        parts.push((Part::Select(Control::Model, model, None), m));
        let efforts = effort_offers(profile.agent, listed, &profile.model, &profile.effort);
        if efforts.len() > 1 || !profile.effort.is_empty() || self.on_its_way(Control::Effort).is_some() {
            let effort = self.on_its_way(Control::Effort).map_or_else(|| crate::models::effort_label(&profile.effort), str::to_owned);
            let e = Rect { x: m.x + m.width + px(6.), width: select_w(&effort).min((row.x + row.width - m.x - m.width - px(6.)).max(0)), ..m };
            parts.push((Part::Select(Control::Effort, effort, None), e));
        }
        for control in [Control::Model, Control::Effort] {
            if let Some(why) = self.refusal(control) {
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
        parts.push((Part::Field(Control::Arguments, example.into()), centred(row, row.width, CONTROL)));
        if let Some(why) = self.refusal(Control::Arguments).or(self.refusal(Control::Remove)) {
            line(&mut parts, &mut y, value_x, section.said(why), Ink::Blocked);
        }
        // Its variables, each a chip with its name and an ×, never a value;
        // then Add a variable. Where its computer cannot change one alone,
        // their names.
        if section.setup || !profile.environment.is_empty() {
            let row = set(&mut parts, &mut y, "Environment");
            self.variable_rows(&mut parts, &mut y, row, &profile.environment, section.setup, scale);
            if let Some(why) = self.refusal(Control::Variable) {
                line(&mut parts, &mut y, value_x, section.said(why), Ink::Blocked);
            }
        }
        if !section.problems.is_empty() {
            y += px(10.);
            for problem in &section.problems {
                line(&mut parts, &mut y, r.x, problem.clone(), Ink::Blocked);
            }
        }
        (parts, y - r.y)
    }

    /// Whether the Copy Command of `spot` was pressed a moment ago.
    fn was_copied(&self, spot: &Spot) -> bool {
        self.copied.as_ref().is_some_and(|(copied, at)| copied == spot && at.elapsed() < COPIED_FOR)
    }

    /// Whether `spot` is the Update or "Update N agents" that was pressed
    /// and waits.
    fn waits(&self, spot: &Spot) -> bool {
        self.pressing.as_ref().is_some_and(|pressing| pressing.spot == *spot)
    }

    /// The controls Tab goes through, in the detail's order.
    fn controls(&self, layout: &Layout) -> Vec<Spot> {
        let mut controls: Vec<Spot> = layout.parts.iter().chain(&layout.foot).filter_map(|(part, _)| part.spot()).collect();
        controls.dedup();
        // A variable's × is drawn first, to be found first under the
        // pointer; the keys come to its chip first.
        for at in 1..controls.len() {
            if matches!((&controls[at - 1], &controls[at]), (Spot::Unset(cross), Spot::Chip(chip)) if cross == chip) {
                controls.swap(at - 1, at);
            }
        }
        controls
    }

    /// Leaves the field that holds the keys: what was typed is kept.
    fn blur(&mut self, waker: &Waker) {
        if let Some(Spot::Field(control)) = self.focus {
            self.focus = None;
            // What a person types for a program or a variable is set by
            // Return alone: the field stays as it is.
            if !matches!(control, Control::Add | Control::Program | Control::Variable | Control::VariableName) {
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
                    Spot::Field(Control::Add | Control::NewProgram | Control::NewArguments | Control::NewHome | Control::Variable | Control::VariableName)
                        | Spot::Select(Control::NewModel | Control::NewEffort)
                        | Spot::FormAgent(_)
                        | Spot::FormSignIn(_)
                        | Spot::ChooseFolder
                        | Spot::AddAgent
                        | Spot::AddOwn
                        | Spot::AddSave
                        | Spot::AddVariable
                        | Spot::Chip(_)
                        | Spot::Unset(_)
                );
        }
        matches!(
            spot,
            Spot::Select(Control::Model | Control::Effort)
                | Spot::OwnLogin(_)
                | Spot::SharedLogin(_)
                | Spot::Remove(_)
                | Spot::ChangeProgram
                | Spot::Chip(_)
                | Spot::Unset(_)
                | Spot::AddVariable
                | Spot::Field(Control::Name | Control::Arguments | Control::Program | Control::Variable | Control::VariableName)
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
            Spot::Tab(at) => self.choose_tab(at),
            Spot::Refresh => return Outcome::Refresh,
            Spot::UpdateAll => {
                let ids = self.section().map(Section::updatable).unwrap_or_default();
                self.press_update(spot, ids, waker);
            }
            Spot::Row(pick) => {
                self.adding = None;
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
                self.press_update(spot, ids, waker);
            }
            Spot::Copy(ref id) => {
                let command = self.section().and_then(|s| s.connection.version(id)).map(|told| told.command).unwrap_or_default();
                if !command.is_empty() && view.set_pasteboard_text(&command).is_ok() {
                    self.copied = Some((spot, Instant::now()));
                    waker.wake_after(COPIED_FOR + Duration::from_millis(5));
                }
            }
            Spot::OwnLogin(id) => self.own_login(&id, true, waker),
            Spot::SharedLogin(id) => self.own_login(&id, false, waker),
            Spot::Field(control) => self.focus = Some(Spot::Field(control)),
            Spot::Select(Control::Model | Control::NewModel) => return Outcome::Models(layout.rect(self, &spot).unwrap_or_default()),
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
            Spot::AddAgent => return Outcome::Agents(layout.rect(self, &spot).unwrap_or_default()),
            Spot::AddOwn => {
                if let Some(adding) = &mut self.adding {
                    adding.own = !adding.own;
                }
            }
            Spot::AddSave => self.add(waker),
            Spot::AddCancel => self.cancel_add(),
            Spot::ChangeProgram => self.change_program(),
            Spot::Chip(name) => self.ask_variable(Some(name)),
            Spot::Unset(name) => self.unset(&name, waker),
            Spot::AddVariable => self.ask_variable(None),
            Spot::Duplicate(id) => self.duplicate(&id),
        }
        Outcome::Stay
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        let outcome = self.take(view, event, size, scale);
        // What a key or a press put the focus on, or opened, is scrolled
        // into the detail's view.
        if matches!(event, Event::Key(_)) || matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Down) {
            self.show_focus(size, scale);
        }
        outcome
    }

    /// Scrolls the detail so that the part with the focus is in its view,
    /// with what is said under it.
    fn show_focus(&mut self, size: (usize, usize), scale: f64) {
        let Some(spot) = self.focus.clone() else { return };
        let layout = self.lay_out(size, scale);
        if layout.foot.iter().any(|(part, _)| part.spot().as_ref() == Some(&spot)) {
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
        let room = f64::from((layout.detail_full - (layout.detail_view.height - (18. * scale) as i32)).max(0)) / scale;
        self.detail_top = (self.detail_top + by).clamp(0., room);
    }

    fn take(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let waker = view.waker();
        let layout = self.lay_out(size, scale);
        let field = match self.focus {
            Some(Spot::Field(control)) => Some(control),
            _ => None,
        };
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                match (key.code, held) {
                    // Esc: a field first, then a question or the form, then
                    // the page.
                    // Esc in a form its computer makes whole: the variable
                    // being given a value first; then, where something was
                    // typed, a question once; then the form.
                    (0x35, _) if self.adding.is_some() && self.section().is_some_and(|section| section.setup) => {
                        if self.variable.is_some() {
                            self.variable = None;
                            self.forget_refusal(Control::Add);
                            self.focus = Some(Spot::AddVariable);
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
                        None if self.adding.is_some() => self.cancel_add(),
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
                            self.blur(&waker);
                            self.focus = Some(controls[next].clone());
                            if let Some(Spot::Field(control)) = self.focus
                                && let Some(field) = self.field(control)
                            {
                                field.select_all();
                            }
                        }
                    }
                    // In that form ⌘Return adds; Return goes on to the next
                    // field, and adds from the last.
                    (0x24 | 0x4c, modifiers::COMMAND) if self.adding.is_some() => self.add(&waker),
                    (0x24 | 0x4c, 0) if self.adding.is_some() && self.section().is_some_and(|section| section.setup) && matches!(field, Some(Control::Add | Control::NewHome | Control::NewProgram | Control::NewArguments)) => match field {
                        Some(Control::Add) if self.adding.as_ref().is_some_and(|adding| adding.folder && has_login(adding.agent)) => self.focus = Some(Spot::Field(Control::NewHome)),
                        Some(Control::Add | Control::NewHome) => self.focus = Some(Spot::Field(Control::NewProgram)),
                        Some(Control::NewProgram) => self.focus = Some(Spot::Field(Control::NewArguments)),
                        _ => self.add(&waker),
                    },
                    (0x24 | 0x4c, 0) => match (field, self.focus.clone()) {
                        (Some(Control::Add), _) => self.add(&waker),
                        (Some(control), _) => self.keep(control, &waker),
                        (None, Some(spot)) => return self.press(view, spot, &layout, &waker),
                        (None, None) => {}
                    },
                    (0x31, 0) if field.is_none() && self.focus == Some(Spot::AddOwn) => {
                        return self.press(view, Spot::AddOwn, &layout, &waker);
                    }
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
                    _ if field.is_some_and(|control| self.held(&Spot::Field(control))) => {}
                    _ => {
                        if let Some(control) = field
                            && let Some(text) = self.field(control)
                            && text.edit_key(view, key)
                        {
                            self.forget_refusal(control);
                        }
                    }
                }
            }
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } if field.is_some_and(|control| self.held(&Spot::Field(control))) => {}
            Event::Text(words) | Event::Paste(words) if field.is_some() => {
                let control = field.unwrap_or(Control::Name);
                if let Some(text) = self.field(control) {
                    text.clear_composing();
                    if text.insert(words, matches!(event, Event::Paste(_))) {
                        self.forget_refusal(control);
                        if let Some(adding) = &mut self.adding {
                            adding.asked = false;
                        }
                    }
                }
            }
            Event::Marked { text, selected } if field.is_some() => {
                if let Some(field) = field.and_then(|control| self.field(control)) {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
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
                if layout.rows_view.contains(x, y) {
                    let room = f64::from((layout.rows_full - layout.rows_view.height).max(0)) / scale;
                    self.list_top = (self.list_top - by).clamp(0., room);
                } else if layout.detail_view.contains(x, y) {
                    let room = f64::from((layout.detail_full - (layout.detail_view.height - (18. * scale) as i32)).max(0)) / scale;
                    self.detail_top = (self.detail_top - by).clamp(0., room);
                }
                self.hover = None;
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let spot = layout.at(self, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match &spot {
                            Some(Spot::Field(_)) => Pointer::Text,
                            Some(spot) if spot.pressable() => Pointer::Link,
                            _ => Pointer::Arrow,
                        });
                        self.hover = spot;
                    }
                    MouseKind::Down if !layout.sheet.contains(mouse.x, mouse.y) => {
                        self.blur(&waker);
                        return Outcome::Close;
                    }
                    MouseKind::Down => match spot {
                        Some(Spot::Field(control)) => {
                            if field != Some(control) {
                                self.blur(&waker);
                            }
                            if self.held(&Spot::Field(control)) {
                                return Outcome::Stay;
                            }
                            self.focus = Some(Spot::Field(control));
                            let r = layout.rect(self, &Spot::Field(control)).unwrap_or_default();
                            let pad = (10. * scale).round() as i32;
                            let inner = Rect { x: r.x + pad, width: r.width - 2 * pad, ..r };
                            let style = face(control);
                            if let Some(text) = self.field(control) {
                                text.locate_in(style, mouse.x, inner, scale, mouse.modifiers & modifiers::SHIFT != 0, mouse.clicks);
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
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn forget_refusal(&mut self, control: Control) {
        if self.refused.as_ref().is_some_and(|(.., at, _)| *at == control) {
            self.refused = None;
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
        marks.push(card::filled(Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 }, 0., 1., scrim(theme)));
        sheet_frame(layout.sheet, RADIUS, scale, theme, marks);
        let mut p = Paint { marks, scale };
        let mut caret = Rect::default();
        let clock = (limits::now(), new_tab::offset());
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot) || self.waits(spot);
        let focused = |spot: &Spot| self.focus.as_ref() == Some(spot);
        // The head.
        p.text(layout.title, "Agents", Style::Dialog, Align::Start, c.label);
        if let Some(r) = layout.tabs_box {
            p.fill(r, 8., c.tile);
            for &(at, t) in &layout.tabs {
                let chosen = at == self.tab;
                if chosen {
                    p.fill(Rect { y: t.y + p.px(1.), ..t }, 6., [0, 0, 0, if theme.is_dark() { 0x40 } else { 0x14 }]);
                    p.fill(t, 6., tint(c.chosen, 0xff));
                } else if lit(&Spot::Tab(at)) {
                    p.fill(t, 6., c.hover);
                }
                let ink = if chosen || lit(&Spot::Tab(at)) { c.label } else { c.secondary };
                p.text(Rect { x: t.x + p.px(8.), width: t.width - p.px(16.), ..t }, &visible(&self.sections[at].title), Style::Message, Align::Center, ink);
            }
        }
        {
            let r = layout.refresh;
            if lit(&Spot::Refresh) || focused(&Spot::Refresh) {
                p.fill(r, 8., c.hover);
            }
            let ink = if lit(&Spot::Refresh) { c.label } else { c.secondary };
            p.sized(Rect { x: r.x + p.px(11.), width: p.px(14.), ..r }, Icon::Refresh, 14., ink);
            if let Some(words) = &layout.checked {
                p.text(Rect { x: r.x + p.px(32.), width: r.width - p.px(43.), ..r }, words, Style::Entry, Align::Start, ink);
            }
        }
        if let Some((r, words)) = &layout.update_all {
            draw_button(&mut p, *r, words, self.update_look(), lit(&Spot::UpdateAll), focused(&Spot::UpdateAll), theme);
        }
        if let Some(r) = layout.esc {
            p.fill(r, 5., c.rule);
            p.fill(Rect { x: r.x + 1, y: r.y + 1, width: r.width - 2, height: r.height - 2 }, 4., tint(c.card, 0xff));
            p.text(r, "esc", Style::Age, Align::Center, c.tertiary);
        }
        let hair = p.px(1.).max(1);
        p.fill(Rect { x: layout.sheet.x, y: layout.head.y + layout.head.height, width: layout.sheet.width, height: hair }, 0., c.rule);
        let Some(section) = self.section() else { return caret };
        if let Some(r) = layout.earlier {
            p.text(r, &Agents::without_profiles(section), Style::Quiet, Align::Start, c.secondary);
            return caret;
        }
        p.fill(Rect { x: layout.list.x + layout.list.width, y: layout.body.y, width: hair, height: layout.body.height }, 0., c.rule);
        // The list.
        let edge = p.px(2.);
        let view = layout.rows_view;
        p.marks.push(Mark::Clip(Some(Rect { x: view.x, y: view.y - edge, width: view.width, height: view.height + 2 * edge })));
        // The profile the form makes, chosen in the chosen one's place.
        if let (Some(r), Some(adding)) = (layout.making, &self.adding) {
            p.fill(r, 10., c.tab);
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
            if self.chosen.as_ref() == Some(pick) && layout.making.is_none() {
                p.fill(*r, 10., c.tab);
            } else if lit(&spot) {
                p.fill(*r, 10., c.hover);
            }
            let tile = Rect { x: r.x + p.px(10.), y: r.y + (r.height - p.px(TILE)) / 2, width: p.px(TILE), height: p.px(TILE) };
            let (agent, profile) = match pick {
                Pick::Profile(id) => (section.profile(id).map(|profile| profile.agent), section.profile(id)),
                Pick::Missing(agent) => (Some(*agent), None),
            };
            draw_tile(&mut p, tile, agent, profile.is_none(), theme);
            if layout.tiles {
                if let Some(profile) = profile
                    && Self::row_behind(section, profile)
                {
                    p.fill(Rect { x: tile.x + tile.width - p.px(4.), y: tile.y - p.px(2.), width: p.px(6.), height: p.px(6.) }, 3., tint(theme.accent(), 0xff));
                }
                continue;
            }
            // From the end back: Sign in…, or the ring and what is left,
            // and the dot of an update.
            let mut end = r.x + r.width - p.px(10.);
            if let Some(profile) = profile {
                if let Some(b) = layout.row_sign_in(self, &profile.id, *r) {
                    draw_button(&mut p, b, "Sign in…", Look::Plain, lit(&Spot::RowSignIn(profile.id.clone())), false, theme);
                    end = b.x - p.px(6.);
                } else if let Some((left, tone)) = self.row_left(section, &profile.id) {
                    let words = format!("{left}%");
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
                if Self::row_behind(section, profile) {
                    let dot = Rect { x: end - p.px(6.), y: r.y + (r.height - p.px(6.)) / 2, width: p.px(6.), height: p.px(6.) };
                    p.fill(dot, 3., tint(theme.accent(), 0xff));
                    end = dot.x - p.px(6.);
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
                if name_w + gap + account_w <= first.width {
                    p.text(first, name, Style::Quiet, Align::Start, if dim { c.tertiary } else { c.label });
                    p.text(Rect { x: first.x + name_w + gap, width: first.width - name_w - gap, ..first }, &account, Style::Quiet, Align::Start, c.secondary);
                } else {
                    p.text(first, &account, Style::Quiet, Align::Start, if dim { c.tertiary } else { c.label });
                }
            }
            let lines = self.second_lines(section, pick);
            let said = lines.iter().find(|said| wide(Style::Message, said, scale) <= second.width).or(lines.last()).cloned().unwrap_or_default();
            p.text(second, &said, Style::Message, Align::Start, c.tertiary);
        }
        p.marks.push(Mark::Clip(None));
        if let Some(r) = layout.add {
            if lit(&Spot::Add) || focused(&Spot::Add) {
                p.fill(r, 10., c.hover);
            }
            let ink = if lit(&Spot::Add) { c.label } else { c.secondary };
            p.sized(Rect { x: r.x + p.px(10.), width: p.px(16.), ..r }, Icon::Plus, 16., ink);
            if !layout.tiles {
                p.text(Rect { x: r.x + p.px(36.), width: r.width - p.px(44.), ..r }, "New profile", Style::Quiet, Align::Start, ink);
            }
        }
        if let Some(r) = layout.more {
            if lit(&Spot::More) {
                p.fill(r, 8., c.hover);
            }
            p.icon(r, Icon::More, if lit(&Spot::More) { c.label } else { c.tertiary });
        }
        // The detail.
        let view = layout.detail_view;
        p.marks.push(Mark::Clip(Some(view)));
        let told = self.chosen_id().and_then(|id| self.reading(id));
        for (part, r) in layout.parts.iter().chain(&layout.foot) {
            if layout.foot.iter().any(|(_, at)| at == r) && !matches!(p.marks.last(), Some(Mark::Clip(None))) {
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
                Part::Caption(words) => p.text(*r, &words.to_uppercase(), Style::Caption, Align::Start, c.tertiary),
                Part::Window(at) => {
                    if let Some(Told::Left(usage, _)) = &told
                        && let Some(window) = usage.windows.get(*at)
                    {
                        limits::draw(&mut p, *r, window, limits::PAGE, clock, theme);
                    }
                }
                Part::Label(words) => p.text(*r, words, Style::Quiet, Align::Start, c.secondary),
                // Held while a change of its account is on its way: quiet.
                Part::Button(spot, words, look) if self.held(spot) => {
                    if *look == Look::Plain {
                        p.fill(*r, 8., c.tile);
                    }
                    p.text(*r, words, Style::Entry, Align::Center, c.tertiary);
                }
                Part::Button(spot, words, look) => draw_button(&mut p, *r, words, *look, lit(spot), focused(spot), theme),
                Part::Field(control, hint) => {
                    let spot = Spot::Field(*control);
                    let has = focused(&spot);
                    if has {
                        card::ring(&mut p, *r, 8., theme);
                    }
                    p.fill(*r, 8., c.tile);
                    let inner = Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..*r };
                    let field = self.field_of(*control);
                    if let Some(field) = field
                        && let Some(at) = field.paint_in(face(*control), &mut p, theme, inner, has, hint)
                    {
                        caret = at;
                    }
                    if self.on_its_way(*control).is_some() || (*control == Control::Add && self.adding_sent()) {
                        p.sized(Rect { x: r.x + r.width - p.px(24.), width: p.px(16.), ..*r }, Icon::Spinner(0), 12., c.tertiary);
                    }
                }
                Part::Select(control, words, agent) => {
                    let spot = part.spot().unwrap_or(Spot::Select(*control));
                    if focused(&spot) {
                        card::ring(&mut p, *r, 8., theme);
                    }
                    p.fill(*r, 8., if lit(&spot) { c.tab } else { c.tile });
                    let mut x = r.x + p.px(10.);
                    if let Some(agent) = agent {
                        let side = p.px(16.);
                        draw_tile(&mut p, Rect { x, y: r.y + (r.height - side) / 2, width: side, height: side }, Some(*agent), false, theme);
                        x += p.px(24.);
                    }
                    let quiet = self.on_its_way(*control).is_some() || self.held(&spot);
                    p.text(Rect { x, width: r.x + r.width - p.px(27.) - x, ..*r }, &visible(words), Style::Quiet, Align::Start, if quiet { c.tertiary } else { c.label });
                    p.sized(Rect { x: r.x + r.width - p.px(21.), width: p.px(12.), ..*r }, Icon::Down, 12., c.secondary);
                }
                Part::Check(on, words) => {
                    if focused(&Spot::AddOwn) {
                        card::ring(&mut p, *r, 7., theme);
                    }
                    let mark = Rect { x: r.x + p.px(2.), y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                    p.fill(mark, 4., if *on { tint(theme.accent(), 0xff) } else { tint(c.label, 0x20) });
                    if *on {
                        p.icon(mark, Icon::Check, [0xff, 0xff, 0xff]);
                    }
                    p.text(Rect { x: mark.x + p.px(24.), width: r.width - p.px(26.), ..*r }, words, Style::Quiet, Align::Start, c.label);
                }
                Part::Chip(name, cross) => {
                    let spot = Spot::Chip(name.clone());
                    if focused(&spot) {
                        card::ring(&mut p, *r, 7., theme);
                    }
                    let quiet = self.held(&spot);
                    p.fill(*r, 7., if lit(&spot) && !quiet { c.tab } else { c.tile });
                    let room = r.width - p.px(9.) - if *cross { p.px(24.) } else { p.px(9.) };
                    p.text(Rect { x: r.x + p.px(9.), width: room.max(0), ..*r }, name, Style::Code, Align::Start, if quiet { c.tertiary } else { c.label });
                }
                Part::Cross(name) => {
                    let spot = Spot::Unset(name.clone());
                    if focused(&spot) {
                        let around = Rect { x: r.x, y: r.y + p.px(3.), width: r.width - p.px(4.), height: r.height - p.px(6.) };
                        card::ring(&mut p, around, 6., theme);
                    }
                    let ink = if (lit(&spot) || focused(&spot)) && !self.held(&spot) { c.label } else { c.tertiary };
                    p.sized(Rect { x: r.x + p.px(4.), width: p.px(10.), ..*r }, Icon::Close, 9., ink);
                }
                Part::Plus(spot, words) => {
                    let ink = if self.held(spot) { c.tertiary } else if lit(spot) || focused(spot) { c.label } else { c.secondary };
                    p.sized(Rect { width: p.px(13.), ..*r }, Icon::Plus, 13., ink);
                    p.text(Rect { x: r.x + p.px(18.), width: r.width - p.px(18.), ..*r }, words, Style::Entry, Align::Start, ink);
                }
                Part::AgentChip(agent, chosen) => {
                    let spot = Spot::FormAgent(*agent);
                    if focused(&spot) {
                        card::ring(&mut p, *r, 9., theme);
                    }
                    // The chosen one's edge in the accent, inside it: its
                    // face, which lets through what is under it, on the
                    // card's.
                    if *chosen {
                        p.fill(*r, 9., tint(theme.accent(), 0xff));
                        let edge = p.px(1.5);
                        let inside = Rect { x: r.x + edge, y: r.y + edge, width: r.width - 2 * edge, height: r.height - 2 * edge };
                        p.fill(inside, 7.5, tint(c.card, 0xff));
                        p.fill(inside, 7.5, c.tile);
                    } else {
                        p.fill(*r, 9., if lit(&spot) { c.tab } else { c.tile });
                    }
                    let side = p.px(18.);
                    let at = Rect { x: r.x + p.px(7.), y: r.y + (r.height - side) / 2, width: side, height: side };
                    draw_tile(&mut p, at, Some(*agent), false, theme);
                    let x = r.x + p.px(7. + 18. + 8.);
                    p.text(Rect { x, width: (r.x + r.width - x).max(0), ..*r }, agent.title(), Style::Entry, Align::Start, if *chosen || lit(&spot) { c.label } else { c.secondary });
                }
                Part::Ground => p.fill(*r, 8., c.tile),
                Part::Segment(who, words, on) => {
                    let spot = Spot::FormSignIn(who.clone());
                    if focused(&spot) {
                        card::ring(&mut p, *r, 6., theme);
                        p.fill(*r, 6., c.tile);
                    }
                    if *on {
                        p.fill(*r, 6., tint(c.chosen, 0xff));
                    } else if lit(&spot) {
                        p.fill(*r, 6., c.hover);
                    }
                    p.text(*r, words, Style::Entry, Align::Center, if *on || lit(&spot) { c.label } else { c.secondary });
                }
                Part::Rule => p.fill(*r, 0., c.rule),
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
            let _ = writeln!(out, "agents-tab {} {r}{} | {}", self.sections[at].computer, if at == self.tab { " chosen" } else { "" }, self.sections[at].title);
        }
        let _ = writeln!(out, "button agents-refresh {}{}", layout.refresh, focused(&Spot::Refresh));
        if let Some(words) = section.checked().map(|read| super::checked_words(read, limits::now())) {
            let _ = writeln!(out, "agents-checked {}{} | {words}", computer, if layout.checked.is_some() { "" } else { " hidden" });
        }
        if let Some((r, words)) = &layout.update_all {
            let look = if self.update_look() == Look::Primary { "" } else { " plain" };
            let _ = writeln!(out, "button agents-update-all {computer} {r}{}{}{look} | {words}", if self.waits(&Spot::UpdateAll) { " pressed" } else { "" }, focused(&Spot::UpdateAll));
        }
        if layout.earlier.is_some() {
            let what = if section.unread { "agents-reading" } else { "agents-earlier" };
            let _ = writeln!(out, "{what} {computer} | {}", Agents::without_profiles(section));
            return out;
        }
        let ends = |profile: &Profile| -> String {
            if let Some((left, tone)) = self.row_left(section, &profile.id) {
                let tone = match tone {
                    Tone::Warning => "low",
                    Tone::Error => "out",
                    _ => "plain",
                };
                return format!("{tone} {left}%");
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
                    let update = if Self::row_behind(section, profile) { " update" } else { "" };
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
        if let Some(r) = layout.add {
            let _ = writeln!(out, "button agents-add {computer} {r}");
        }
        if let Some(r) = layout.more {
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
        let version = layout.parts.iter().find_map(|(part, r)| match part {
            Part::Version(words) => Some((words.as_str(), *r)),
            _ => None,
        });
        let state = layout.parts.iter().find_map(|(part, r)| match part {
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
        for (part, r) in layout.parts.iter().chain(&layout.foot) {
            match part {
                Part::Caption(words) => _ = writeln!(out, "agents-caption {name} | {words}"),
                Part::Window(at) => {
                    if let Some(Told::Left(usage, _)) = &told
                        && let Some(window) = usage.windows.get(*at)
                    {
                        let _ = writeln!(out, "agents-window {name} {r} {}", limits::describe(window, clock));
                    }
                }
                Part::Words(words, ink, _) => {
                    let kind = match ink {
                        Ink::Blocked => "refused",
                        _ => "says",
                    };
                    let _ = writeln!(out, "agents-{kind} {name} | {words}");
                }
                Part::Label(_) | Part::Rule | Part::Ground | Part::Tile(..) | Part::Name(..) | Part::Version(_) | Part::State(..) => {}
                Part::Chip(variable, true) => {
                    let spot = Spot::Chip(variable.clone());
                    let held = if self.held(&spot) { " held" } else { "" };
                    let _ = writeln!(out, "button agents-chip {name} {variable} {r}{held}{} | {variable}", focused(&spot));
                }
                Part::Chip(variable, false) => _ = writeln!(out, "agents-variable {name} {variable} {r} | {variable}"),
                Part::Cross(variable) => {
                    let spot = Spot::Unset(variable.clone());
                    let held = if self.held(&spot) { " held" } else { "" };
                    let _ = writeln!(out, "button agents-unset {name} {variable} {r}{held} | ×");
                }
                Part::Plus(spot, words) => {
                    let held = if self.held(spot) { " held" } else { "" };
                    let _ = writeln!(out, "button agents-{} {name} {r}{held}{} | {words}", spot.word(), focused(spot));
                }
                Part::AgentChip(agent, chosen) => {
                    let spot = Spot::FormAgent(*agent);
                    let _ = writeln!(out, "button agents-new-agent {computer}.{} {r}{}{} | {}", agent.name(), if *chosen { " chosen" } else { "" }, focused(&spot), agent.title());
                }
                Part::Segment(who, words, on) => {
                    let spot = Spot::FormSignIn(who.clone());
                    let _ = writeln!(out, "button agents-new-sign-in {computer}.{who} {r}{}{} | {words}", if *on { " chosen" } else { "" }, focused(&spot));
                }
                Part::Button(spot, words, _) => {
                    let pressed = if self.waits(spot) { " pressed" } else if self.was_copied(spot) { " copied" } else { "" };
                    let held = if self.held(spot) { " held" } else { "" };
                    let _ = writeln!(out, "button agents-{} {name} {r}{pressed}{held}{} | {words}", spot.word(), focused(spot));
                }
                Part::Field(control, hint) => {
                    let value = self.field_of(*control).map(|field| field.value.clone()).unwrap_or_default();
                    // What stands in it quietly while it is empty.
                    if value.is_empty() && !hint.is_empty() {
                        let _ = writeln!(out, "agents-hint {} | {hint}", control.word());
                    }
                    let sending = if self.on_its_way(*control).is_some() { " sending" } else if self.held(&Spot::Field(*control)) { " held" } else { "" };
                    // Where the caret is, or what is selected, while it is in it.
                    let caret = self.field_of(*control).map(|field| field.describe()).unwrap_or_default();
                    let caret = if self.focus == Some(Spot::Field(*control)) { caret } else { String::new() };
                    let _ = writeln!(out, "agents-field {} {r}{}{caret}{sending} | {value}", control.word(), focused(&Spot::Field(*control)));
                }
                Part::Select(control, words, _) => {
                    let spot = part.spot().unwrap_or(Spot::Select(*control));
                    let sending = if self.on_its_way(*control).is_some() { " sending" } else if self.held(&spot) { " held" } else { "" };
                    let _ = writeln!(out, "agents-select {} {r}{}{sending} | {words}", control.word(), focused(&spot));
                }
                Part::Check(on, _) => {
                    let folder = self.adding.as_ref().map(Self::proposed).unwrap_or_default();
                    let _ = writeln!(out, "agents-form-own {r} {}{} | {folder}", if *on { "on" } else { "off" }, focused(&Spot::AddOwn));
                }
            }
        }
        if let Some(focus) = &self.focus {
            let _ = writeln!(out, "agents-focus {}", focus.word());
        }
        out
    }
}

/// The face of what is typed in a field: fixed-width for arguments.
fn face(control: Control) -> Style {
    if matches!(control, Control::Arguments | Control::Program | Control::NewArguments | Control::NewProgram | Control::NewHome | Control::Variable | Control::VariableName) { Style::Mono } else { Style::Quiet }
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

/// What dims the window under the Agents page: the mock-up's scrim.
fn scrim(theme: &Theme) -> [u8; 4] {
    match (theme.is_dark(), theme.background == [0, 0, 0]) {
        (true, true) => [0, 0, 0, 0x9e],
        (true, false) => [10, 11, 14, 0x8c],
        (false, _) => [40, 46, 60, 0x47],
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

/// A button: plain on the tile's ground, the accent's, quiet, or red.
fn draw_button(p: &mut Paint<'_, '_>, r: Rect, words: &str, look: Look, lit: bool, focused: bool, theme: &Theme) {
    let c = &theme.chrome;
    if focused {
        card::ring(p, r, 8., theme);
    }
    let white = [0xff, 0xff, 0xff];
    let (ground, ink, style) = match look {
        Look::Plain => (Some(if lit { c.tab } else { c.tile }), c.label, Style::Entry),
        Look::Primary => (Some(tint(theme.accent(), if lit { 0xe0 } else { 0xff })), white, Style::Tab),
        Look::Danger => (Some(tint(c.status[4], if lit { 0xe0 } else { 0xff })), white, Style::Tab),
        Look::Quiet => (lit.then_some(c.hover), if lit { c.label } else { c.secondary }, Style::Entry),
    };
    if let Some(ground) = ground {
        p.fill(r, 8., ground);
    }
    p.text(r, words, style, Align::Center, ink);
}

/// The sheet: its shadow, a hairline edge, and its face, `radius` round.
pub(super) fn sheet_frame(sheet: Rect, radius: f64, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let px = |points: f64| (points * scale).round() as i32;
    let dark = theme.is_dark();
    let far = if dark { [0, 0, 0, 0xb3] } else { [0x14, 0x1e, 0x3c, 0x38] };
    marks.push(Mark::Shadow { x: sheet.x, y: sheet.y + px(18.), width: sheet.width.max(0) as u16, height: sheet.height.max(0) as u16, radius: px(radius) as u16, soft: px(60.) as u16, color: far });
    let ring = px(0.5).max(1);
    marks.push(card::filled(Rect { x: sheet.x - ring, y: sheet.y - ring, width: sheet.width + 2 * ring, height: sheet.height + 2 * ring }, radius + 0.5, scale, theme.chrome.edge));
    marks.push(card::filled(sheet, radius, scale, tint(theme.chrome.card, 0xff)));
}

#[cfg(test)]
mod tests {
    use super::super::tests::{profile, version};
    use super::*;
    use crate::app::connection::Connection;
    use crate::usage::{Kind, Usage, Window};

    /// The lab: Claude Code Personal 12% and Work 81%, Codex 59% and behind,
    /// Pi on its own key, Antigravity signed out, OpenCode not installed.
    fn lab() -> Agents {
        let now = limits::now();
        let window = |kind, scope: &str, used, resets| Window { kind, scope: scope.into(), used, resets: Some(now + resets), binds: false };
        let usage = |plan: &str, used: f32| Told::Left(Usage { plan: plan.into(), windows: vec![window(Kind::FiveHours, "", 10., 10_000), window(Kind::Week, "", used, 300_000), window(Kind::Week, "Opus", 6., 300_000)] }, Some(1));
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

    fn apart(one: &Rect, other: &Rect) -> bool {
        one.x + one.width <= other.x || other.x + other.width <= one.x || one.y + one.height <= other.y || other.y + other.height <= one.y
    }

    #[test]
    fn the_page_is_a_sheet_of_900_by_660_whose_list_narrows_first_and_nothing_overlaps_in_any_window() {
        let mut page = lab();
        for chosen in ["claude@work", "codex", "pi", "agy"] {
            page.choose(Pick::Profile(chosen.into()));
            for scale in [1., 2.] {
                for (width, height) in [(1360., 850.), (1280., 800.), (900., 700.), (700., 600.), (480., 600.), (320., 480.)] {
                    let size = ((width * scale) as usize, (height * scale) as usize);
                    let layout = page.lay_out(size, scale);
                    let said = format!("{chosen} {width}×{height}@{scale}");
                    let points = |r: Rect| (f64::from(r.width) / scale).round();
                    if width >= 1000. {
                        assert_eq!((points(layout.sheet), (f64::from(layout.sheet.height) / scale).round(), points(layout.list)), (900., 660., 292.), "{said}");
                    }
                    if width == 700. {
                        assert_eq!((points(layout.sheet), points(layout.list)), (652., 220.), "{said}");
                    }
                    assert!(layout.sheet.x >= 0 && layout.sheet.x + layout.sheet.width <= size.0 as i32 && layout.sheet.y + layout.sheet.height <= size.1 as i32, "{said}");
                    // The head's parts, and the detail's, lie apart, within
                    // the sheet.
                    let mut head: Vec<Rect> = vec![layout.title, layout.refresh];
                    head.extend(layout.update_all.iter().map(|(r, _)| *r).chain(layout.esc).chain(layout.tabs.iter().map(|(_, r)| *r)));
                    for (n, part) in head.iter().enumerate() {
                        assert!(part.x >= layout.sheet.x && part.x + part.width <= layout.sheet.x + layout.sheet.width, "{said}: {part:?}");
                        assert!(head[n + 1..].iter().all(|other| apart(part, other)), "{said}: {part:?} {head:?}");
                    }
                    // What scrolls is seen in its view alone, over the foot.
                    let view = layout.detail_view;
                    let seen = |r: &Rect| r.y >= view.y && r.y + r.height <= view.y + view.height;
                    let parts: Vec<(&Part, Rect)> = layout.parts.iter().filter(|(_, r)| seen(r)).chain(&layout.foot).filter(|(part, r)| r.width > 0 && !matches!(part, Part::Rule)).map(|(part, r)| (part, *r)).collect();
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

    #[test]
    fn who_is_signed_in_stands_before_the_folder_in_the_profiles_detail_and_nowhere_else() {
        let mut page = lab();
        let connection = page.sections[0].connection.clone();
        connection.keep_account("claude@work", "work@example.com");
        connection.keep_account("claude", "someone@example.com");
        page.choose(Pick::Profile("claude@work".into()));
        let described = page.describe((2720, 1700), 2.);
        // Then the folder, cut at its front where it has no room.
        let after = described.split("\nagents-says local.claude@work | work@example.com ·\n").nth(1).unwrap_or_default();
        assert!(after.starts_with("agents-says local.claude@work | ") && after.lines().next().is_some_and(|line| line.ends_with("/homes/claude-work")), "{described}");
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
        assert!(described.contains(" | Claude Code · work | Max · 2.1.352 | plain 81%\n"), "{described}");
        assert!(described.contains(" | Claude Code | Max · 2.1.352 | low 12%\n"), "{described}");
        assert!(described.contains("agents-account local.codex ") && described.contains(" update | Codex | Plus · 0.178.0 → 0.179.0 | plain 59%\n"), "{described}");
        assert!(described.contains("\nbutton agents-row-sign-in local.agy "), "{described}");
        assert!(described.contains("\nbutton agents-update-all local ") && described.contains(" | Update 1 agent\n"), "{described}");
        assert!(described.contains("\nagents-tab studio ") && described.contains("\nagents-missing local.opencode "), "{described}");
        // In fewer words where the row has no room, the last the shortest.
        let lines = |pick: Pick| page.second_lines(section, &pick);
        assert_eq!(lines(Pick::Profile("codex".into())), ["Plus · 0.178.0 → 0.179.0", "0.178.0 → 0.179.0", "0.178.0"]);
        assert_eq!(lines(Pick::Missing(Agent::OpenCode))[1], "Not installed");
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
        chips.tell("local", foot::plans(&profiles, |id| connection.reading(id)));
        chips.lay_out((2720, 1700), 2., None);
        let popover = super::super::usage::Popover::new("local".into(), "This Mac".into(), connection.clone(), profiles.clone(), None, Rect { x: 600, y: 1640, width: 200, height: 40 }, 1630);
        let picker = AgentPicker::lab(connection.clone(), Offers { profiles: Some(profiles.clone()), ..Offers::default() });
        // Each account that tells what it has left: Claude Code, Work, Codex.
        let left = vec![12, 81, 59];
        for theme in [&OLED, &DARK, &LIGHT] {
            let drawn = |draw: &dyn Fn(&mut Vec<Mark<'_>>)| {
                let mut marks = Vec::new();
                draw(&mut marks);
                super::super::rings_and_tiles(&marks, theme, 2.)
            };
            let (rings, tiles) = drawn(&|marks| chips.marks(None, theme, marks, 2.));
            assert_eq!((rings, tiles), (left.clone(), vec![Agent::Claude, Agent::Claude, Agent::Codex]), "the chips");
            // The popover's blocks: a tile each; their limits are bars.
            assert_eq!(drawn(&|marks| popover.draw((2720, 1700), 2., theme, marks)).1, [Agent::Claude, Agent::Claude, Agent::Codex], "the popover");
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
    fn a_path_without_room_keeps_its_last_parts() {
        let path = "~/.config/moonship/homes/claude-work";
        let whole = wide(Style::Code, path, 2.);
        assert_eq!(fit_path(path, Style::Code, whole, 2.), path);
        let short = fit_path(path, Style::Code, whole - 2, 2.);
        assert!(short.starts_with("…/") && short.ends_with("/homes/claude-work") && wide(Style::Code, &short, 2.) < whole, "{short}");
        assert_eq!(fit_path(path, Style::Code, wide(Style::Code, "…/claude-work", 2.), 2.), "…/claude-work");
        // Not even its name: the end of it, never its start.
        assert_eq!(fit_path(path, Style::Code, wide(Style::Code, "…ude-work", 2.), 2.), "…ude-work");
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
