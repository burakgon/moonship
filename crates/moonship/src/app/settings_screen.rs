//! The settings screen: a card over the window with every setting. A
//! change is written to the settings file, its own line and no other, as
//! a person would write it, and applied at once. What a new Terminal runs
//! and where it starts are typed, each in a field: return keeps what the
//! field says, if the settings take it; escape, or a click away, leaves
//! the setting as it was, as the card that names a Terminal does. A
//! change that was not kept is told under the rows, with why.

mod interaction;
mod choices;
use choices::{Picker,Values};

pub(crate) use interaction::Action;
use interaction::Hit;
use crate::app::updater::Mode;
use std::borrow::Cow;

use super::glyphs::Style;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::theme::{self, Rgba, Theme};
use crate::settings::{self, Settings};

/// Sizes, in points.
mod size {
    pub const WIDTH: f64 = 400.0;
    pub const PAD: f64 = 20.0;
    /// The title's band, and its baseline.
    pub const TITLE: f64 = 44.0;
    pub const TITLE_BASE: f64 = 28.0;
    /// A setting's row, and the labels' column; and the least a row is, in
    /// a window too short for the rows as they are.
    pub const ROW: f64 = 38.0;
    pub const LABEL: f64 = 100.0;
    pub const CLOSEST: f64 = 30.0;
    /// A control: its height, its corners, its text's baseline, and the
    /// width of a button at either end of a value.
    pub const CONTROL: f64 = 26.0;
    pub const CONTROL_RADIUS: f64 = 7.0;
    pub const CONTROL_BASE: f64 = 17.5;
    pub const BUTTON: f64 = 32.0;
    /// How far the chosen segment sits inside its track.
    pub const INSET: f64 = 2.0;
    /// A field: how far its text is from its ends, the ring around it while
    /// it is typed in, its caret, and how far the selection reaches past
    /// the text on each side.
    pub const FIELD_PAD: f64 = 9.0;
    pub const RING: f64 = 1.5;
    pub const CARET: (f64, f64) = (1.5, 16.0);
    pub const SELECTION_PAD: f64 = 2.0;
    /// A problem's line, and the gap above them; and the most lines shown,
    /// the last saying how many more there are when they do not all fit.
    pub const PROBLEM: f64 = 18.0;
    pub const MOST_PROBLEMS: usize = 3;
    pub const PROBLEM_BASE: f64 = 13.0;
    pub const PROBLEMS_GAP: f64 = 6.0;
    /// The footer, and its baseline.
    pub const FOOT: f64 = 44.0;
    pub const FOOT_BASE: f64 = 26.0;
}

/// How the App looks: as macOS does, or always light, or always dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Auto,
    Light,
    Dark,
}

/// What a control on the screen does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Look(Look),
    /// The light theme before or after the one chosen, as `theme::every`
    /// lists them; and the dark one.
    LightPrevious,
    LightNext,
    DarkPrevious,
    DarkNext,
    FontPrevious,
    FontNext,
    SizeDown,
    SizeUp,
    Sounds(bool),
    Updates(Mode),
    OptionPrevious,
    OptionNext,
    /// The field that says what a new Terminal runs, and the one that says
    /// where it starts: a click opens it, to be typed in.
    Command,
    Folder,
    OpenFile,
    Done,
    Values(Values),
    Pick(usize),
    Apply,
    Back,
    Earlier,
    Later,
}

impl Control {
    /// Its name, as `describe` tells it.
    fn name(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Control::Look(Look::Auto) => "appearance-auto",
            Control::Look(Look::Light) => "appearance-light",
            Control::Look(Look::Dark) => "appearance-dark",
            Control::LightPrevious => "light-previous",
            Control::LightNext => "light-next",
            Control::DarkPrevious => "dark-previous",
            Control::DarkNext => "dark-next",
            Control::FontPrevious => "font-previous",
            Control::FontNext => "font-next",
            Control::SizeDown => "size-down",
            Control::SizeUp => "size-up",
            Control::Sounds(true) => "sounds-on",
            Control::Sounds(false) => "sounds-off",
            Control::Updates(mode) => return Cow::Owned(format!("updates-{}", mode.name())),
            Control::OptionPrevious => "option-previous",
            Control::OptionNext => "option-next",
            Control::Command => "command",
            Control::Folder => "folder",
            Control::OpenFile => "open-file",
            Control::Done => "done",
            Control::Apply => "apply",
            Control::Back => "back",
            Control::Earlier=>"previous-page",
            Control::Later=>"next-page",
            Control::Values(values)=>values.id(),
            Control::Pick(i)=>return Cow::Owned(format!("choice-{i}")),
        })
    }

    /// Whether it is a field, to be typed in.
    pub fn is_field(self) -> bool {
        matches!(self, Control::Command | Control::Folder)
    }
}

/// A field being typed in: which, what it says, and whether all of it is
/// still selected, as it is when the field opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typing {
    pub field: Control,
    pub text: String,
    pub selected: bool,
}

impl Typing {
    /// The field that is not this one.
    pub fn other(&self) -> Control {
        if self.field == Control::Command { Control::Folder } else { Control::Command }
    }
}

/// What became of what a field said when it was to be kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// No field was open, or it said what its setting says: it is closed.
    Nothing,
    /// Its setting, and the value the file is to say: the field stays
    /// open until the file says so, to be left then, or told why not.
    Change(&'static str, String),
    /// The settings would not take it: why is told under the rows, and the
    /// field stays open.
    Refused,
}

/// What an open field shows: its text, or the end of it that fits; how
/// wide that is, in pixels; and whether all of it is selected.
pub struct Typed<'a> {
    pub text: Cow<'a, str>,
    pub width: i32,
    pub selected: bool,
}

/// What a line under the rows tells of: a line of the file, how many more
/// lines there are than fit, or a change that was not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Told {
    Line(usize),
    More,
    Refused,
}

/// What Option does, as the settings screen tells it.
fn option_label(option: desktop::window::OptionKey) -> &'static str {
    use desktop::window::OptionKey;
    match option {
        OptionKey::AltOnUsLayouts => "Automatic",
        OptionKey::Types => "Characters",
        OptionKey::Alt => "Alt",
        OptionKey::LeftAlt => "Left Alt",
        OptionKey::RightAlt => "Right Alt",
    }
}

/// A row's control: segments to choose one of, a value with a button at
/// either end, or a field to type in, with what its setting says and what
/// it shows, faint, while it says nothing.
enum Row {
    Segments(Vec<(Control, &'static str, bool)>),
    Value(Control, String, Control),
    Field(Control, String, &'static str),
}

/// The settings screen, as last laid out.
pub struct SettingsScreen {
    /// The light and dark themes chosen last: each kept while the file
    /// names none of its kind, as when the other alone is chosen.
    chosen: (Theme, Theme),
    /// The monospaced fonts installed, listed when first wanted.
    fonts: Option<Vec<String>>,
    scale: f64,
    card: Rect,
    /// Each row: its label, its control's place and its control.
    rows: Vec<(&'static str, Rect, Row)>,
    /// What is told under the rows: of what, its place, what it says.
    problems: Vec<(Told, Rect, String)>,
    foot: Rect,
    /// Whether the light theme can be chosen, and the dark one: each not
    /// while the other alone is.
    shown: (bool, bool),
    /// The field being typed in; and why a change was not kept, what a
    /// field said or what a control chose, until another is begun.
    typing: Option<Typing>,
    refused: Option<String>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    picker:Option<Picker>,
    offset:usize,
    page_len:usize,
    wheel:f64,
}

impl SettingsScreen {
    /// The screen, remembering `chosen` as the light and dark themes
    /// chosen last.
    pub fn new(chosen: (Theme, Theme)) -> SettingsScreen {
        SettingsScreen {
            chosen,
            fonts: None,
            scale: 1.0,
            card: Rect::default(),
            rows: Vec::new(),
            problems: Vec::new(),
            foot: Rect::default(),
            shown: (true, true),
            typing: None,
            refused: None,
            hover: None,
            pressed: None,
            picker:None,
            offset:0,
            page_len:usize::MAX,
            wheel:0.,
        }
    }

    /// The light and dark themes chosen last, `before` these `settings`.
    pub fn remembered(settings: &Settings, (light, dark): (Theme, Theme)) -> (Theme, Theme) {
        match Self::look(settings) {
            Look::Auto => settings.theme,
            Look::Light => (settings.theme.0, dark),
            Look::Dark => (light, settings.theme.1),
        }
    }

    /// How the settings say the App looks.
    fn look(settings: &Settings) -> Look {
        match settings.theme {
            (light, dark) if light != dark => Look::Auto,
            (theme, _) if theme.is_dark() => Look::Dark,
            _ => Look::Light,
        }
    }

    /// Lays the card out over a window `size` pixels, `scale` to a point,
    /// showing `settings` and the file's `problems`.
    pub fn lay_out(&mut self, size: (usize, usize), scale: f64, settings: &Settings, problems: &[settings::Problem]) {
        let px = |points: f64| (points * scale).round() as i32;
        let look = Self::look(settings);
        self.chosen = Self::remembered(settings, self.chosen);
        self.shown = (look != Look::Dark, look != Look::Light);
        self.scale = scale;
        let (width, height) = (size.0 as i32, size.1 as i32);
        let inset = px(if width<px(432.){7.}else{size::PAD});
        let card_width = px(size::WIDTH).min(width - 2 * inset).max(0);
        let rows: Vec<(&'static str, Row)> = vec![
            ("Appearance", Row::Segments([(Look::Auto, "Auto"), (Look::Light, "Light"), (Look::Dark, "Dark")].into_iter().map(|(choice, text)| (Control::Look(choice), text, look == choice)).collect())),
            ("Light theme", Row::Value(Control::LightPrevious, self.chosen.0.label().to_owned(), Control::LightNext)),
            ("Dark theme", Row::Value(Control::DarkPrevious, self.chosen.1.label().to_owned(), Control::DarkNext)),
            ("Font", Row::Value(Control::FontPrevious, settings.font.clone(), Control::FontNext)),
            ("Size", Row::Value(Control::SizeDown, format!("{} pt", settings.font_size), Control::SizeUp)),
            (
                "Sounds",
                Row::Segments(vec![(Control::Sounds(true), "On", settings.sounds), (Control::Sounds(false), "Off", !settings.sounds)]),
            ),
            (
                "Updates",
                Row::Segments(
                    [(Mode::Download, "Automatic"), (Mode::Check, "Ask"), (Mode::Off, "Off")]
                        .into_iter()
                        .map(|(mode, text)| (Control::Updates(mode), text, settings.updates == mode))
                        .collect(),
                ),
            ),
            (
                if cfg!(target_os = "linux") { "Alt key" } else { "Option key" },
                Row::Value(Control::OptionPrevious, option_label(settings.option).to_owned(), Control::OptionNext),
            ),
            ("Command", Row::Field(Control::Command, settings.command.clone(), "Login shell")),
            ("Folder", Row::Field(Control::Folder, settings.folder.clone(), "~")),
        ];
        // A change that was not kept is told first, then the file's
        // problems, by line.
        let mut told: Vec<(Told, String)> = self.refused.iter().map(|why| (Told::Refused, format!("Not kept: {why}"))).collect();
        told.extend(problems.iter().map(|(line, problem)| (Told::Line(*line), format!("Line {line}: {problem}"))));
        let lines = |count: usize| if count == 0 { 0 } else { px(size::PROBLEMS_GAP) + px(size::PROBLEM) * count.min(size::MOST_PROBLEMS) as i32 };
        let problems_height = lines(told.len());
        // On short windows keep the title and footer fixed and show full
        // rows only. Paging and the scroll wheel move through the same list.
        let around = px(size::TITLE) + problems_height + px(size::FOOT);
        let row = px(size::ROW).min((height - around) / rows.len() as i32).max(px(size::CLOSEST));
        self.page_len=((height-around)/row.max(1)).max(1).min(rows.len() as i32) as usize;
        self.offset=self.offset.min(rows.len()-self.page_len);
        let card_height = (around + row * self.page_len as i32).min(height);
        // What was not kept comes and goes as a field is typed in: the
        // card is where it would be without that line, and reaches down
        // for it, so that the rows stay where they are; higher only as
        // far as the window has no room for that.
        let calm = card_height - (problems_height - lines(problems.len()));
        let top = ((height - calm) / 2).min(height - card_height).max(0);
        self.card = Rect { x: (width - card_width) / 2, y: top, width: card_width, height: card_height };
        let pad=px(if card_width<px(370.){11.}else{size::PAD});
        let left = self.card.x + pad;
        let control_x = left + px(if card_width<px(370.){82.}else{size::LABEL});
        let control_width = (self.card.x + card_width - pad - control_x).max(0);
        let mut y = self.card.y + px(size::TITLE)-row*self.offset as i32;
        self.rows = rows
            .into_iter()
            .map(|(label, kind)| {
                let place = Rect { x: control_x, y: y + (row - px(size::CONTROL)) / 2, width: control_width, height: px(size::CONTROL) };
                y += row;
                (label, place, kind)
            })
            .collect();
        y=self.card.y+px(size::TITLE)+row*self.page_len as i32;
        if !told.is_empty() {
            y += px(size::PROBLEMS_GAP);
        }
        let mut place = || {
            let place = Rect { x: left, y, width: (card_width-2*pad).max(0), height: px(size::PROBLEM) };
            y += px(size::PROBLEM);
            place
        };
        let whole = if told.len() > size::MOST_PROBLEMS { size::MOST_PROBLEMS - 1 } else { told.len() };
        let more = told.len() - whole;
        self.problems = told.into_iter().take(whole).map(|(of, text)| (of, place(), text)).collect();
        if more > 0 {
            self.problems.push((Told::More, place(), format!("And {more} more: the file tells them all.")));
        }
        self.foot = Rect { x: left, y, width:(card_width-2*pad).max(0), height: px(size::FOOT) };
        self.reveal_field();
    }

    /// Opens a field, to be typed in: what its setting says, all of it
    /// selected, so that what is typed replaces it. One open already stays
    /// as it is; another that was open is left, its setting as it was, and
    /// what was told as not kept is told no more.
    pub fn open(&mut self, field: Control, settings: &Settings) {
        if self.typing.as_ref().is_some_and(|typing| typing.field == field) {
            return;
        }
        let text = match field {
            Control::Command => &settings.command,
            Control::Folder => &settings.folder,
            _ => return,
        };
        self.typing = Some(Typing { field, text: text.clone(), selected: true });
        self.reveal_field();
        self.refused = None;
    }

    /// The field being typed in, if one is.
    pub fn typing(&self) -> Option<&Typing> {
        self.typing.as_ref()
    }

    /// Text typed or pasted goes in the field being typed in: it replaces
    /// what is selected, else goes at the end. Only its first line, and no
    /// control character. Whether a field took any.
    pub fn type_in(&mut self, typed: &str) -> bool {
        let Some(typing) = &mut self.typing else { return false };
        let line: String = typed.lines().next().unwrap_or_default().chars().filter(|c| !c.is_control()).collect();
        if line.is_empty() {
            return false;
        }
        if std::mem::take(&mut typing.selected) {
            typing.text.clear();
        }
        typing.text.push_str(&line);
        self.refused = None;
        true
    }

    /// Delete: what is selected, else the last character; with Option, the
    /// last word; with Command, everything, as the find bar takes back.
    pub fn delete(&mut self, held: usize) {
        let Some(typing) = &mut self.typing else { return };
        if std::mem::take(&mut typing.selected) {
            typing.text.clear();
        } else {
            super::pane::delete_text(&mut typing.text, held);
        }
        self.refused = None;
    }

    /// An arrow: nothing is selected any more, and the caret is at the end.
    pub fn deselect(&mut self) {
        if let Some(typing) = &mut self.typing {
            typing.selected = false;
        }
    }

    /// Select All: all the field says is selected again.
    pub fn select_all(&mut self) {
        if let Some(typing) = &mut self.typing {
            typing.selected = true;
        }
    }

    /// Leaves the field being typed in, its setting as it was, and tells
    /// no more of what was not kept. Whether there was either.
    pub fn leave(&mut self) -> bool {
        let told = self.refused.take().is_some();
        self.typing.take().is_some() || told
    }

    /// A click, on the control it began on or on none: on the field being
    /// typed in, it puts the caret after what the field says; anywhere
    /// else, it leaves the field, its setting as it was, and what was not
    /// kept is told no more. Whether anything changed.
    pub fn click(&mut self, control: Option<Control>) -> bool {
        match &mut self.typing {
            Some(typing) if Some(typing.field) == control => std::mem::take(&mut typing.selected),
            _ => self.leave(),
        }
    }

    /// What Copy copies: all the field being typed in says, while all of
    /// it is selected.
    pub fn selected(&self) -> Option<&str> {
        self.typing.as_ref().filter(|typing| typing.selected && !typing.text.is_empty()).map(|typing| typing.text.as_str())
    }

    /// What is to be kept of what the field being typed in says, the
    /// spaces at its ends left out: its setting and the value the file is
    /// to say, when the settings take it and it is not what they say
    /// already; the field is left once the file says so. What says
    /// nothing new leaves it at once. What the settings would not take is
    /// told under the rows, and the field stays open, to be put right.
    pub fn keep(&mut self, settings: &Settings) -> Kept {
        let Some(typing) = &self.typing else { return Kept::Nothing };
        let (name, now) = match typing.field {
            Control::Command => ("command", &settings.command),
            _ => ("folder", &settings.folder),
        };
        // Nothing changed is nothing to keep, whatever has become of what
        // the setting says, as of a folder that is there no more.
        let kept = if typing.text == *now { Ok(now.clone()) } else { settings::typed(name, &typing.text) };
        match kept {
            Ok(value) if value == *now => {
                self.leave();
                Kept::Nothing
            }
            Ok(value) => Kept::Change(name, value),
            Err(why) => {
                self.refuse(why);
                Kept::Refused
            }
        }
    }

    /// Tells under the rows why a change was not kept: what a field said,
    /// or what the file could not be written with. The field being typed
    /// in stays open, its caret after what it says, to be put right.
    pub fn refuse(&mut self, why: String) {
        if let Some(typing) = &mut self.typing {
            typing.selected = false;
        }
        self.refused = Some(why);
    }

    /// The place of the field being typed in.
    fn field_place(&self) -> Option<Rect> {
        let typing = self.typing.as_ref()?;
        self.rows.iter().find(|(_, _, row)| matches!(row, Row::Field(field, ..) if *field == typing.field)).map(|&(_, place, _)| place)
    }

    /// Where the text of the field being typed in starts, and the room it
    /// has.
    pub fn text_room(&self) -> Option<(i32, i32)> {
        let place = self.field_place()?;
        let pad = (size::FIELD_PAD * self.scale).round() as i32;
        Some((place.x + pad, (place.width - 2 * pad).max(0)))
    }

    /// The caret of the field being typed in, after text `width` pixels
    /// wide.
    pub fn caret(&self, width: i32) -> Option<Rect> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let (place, (x, room)) = (self.field_place()?, self.text_room()?);
        let (caret_width, height) = (px(size::CARET.0).max(1), px(size::CARET.1));
        Some(Rect { x: x + width.clamp(0, room), y: place.y + (place.height - height) / 2, width: caret_width, height })
    }

    /// Every control, and its place: a segment, a button, the link.
    fn controls(&self) -> Vec<(Control, Rect)> {
        let px = |points: f64| (points * self.scale).round() as i32;
        if self.picker.is_some(){return self.picker_controls();}
        let mut controls = Vec::new();
        for (label, place, row) in self.rows.iter().skip(self.offset).take(self.page_len) {
            if !self.is_shown(label) {
                continue;
            }
            match row {
                Row::Segments(segments) => {
                    let count = segments.len() as i32;
                    for (i, (control, _, _)) in segments.iter().enumerate() {
                        let (from, to) = (place.width * i as i32 / count, place.width * (i as i32 + 1) / count);
                        controls.push((*control, Rect { x: place.x + from, y: place.y, width: to - from, height: place.height }));
                    }
                }
                Row::Value(before, _, after) => {
                    let button = px(size::BUTTON).min(place.width / 3);
                    controls.push((*before, Rect { width: button, ..*place }));
                    if let Some(kind)=Values::for_row(*before){
                        controls.push((Control::Values(kind),Rect{x:place.x+button,width:place.width-button*2,..*place}));
                    }
                    controls.push((*after, Rect { x: place.x + place.width - button, width: button, ..*place }));
                }
                Row::Field(field, ..) => controls.push((*field, *place)),
            }
        }
        let link = Rect { y: self.foot.y + px(size::FOOT_BASE) - px(15.0), height: px(20.0), width: px(170.0).min(self.foot.width/2), ..self.foot };
        controls.push((Control::OpenFile, link));
        controls.push((Control::Done, self.done()));
        self.page_controls(&mut controls);

        controls
    }

    fn done(&self) -> Rect {
        let px = |n: f64| (n * self.scale).round() as i32;
        let width = px(62.).min(self.foot.width.max(0));
        Rect { x: self.foot.x + self.foot.width - width, y: self.card.y + px(8.), width, height: px(28.) }
    }

    /// Whether a row can be changed: a theme's not while the other kind
    /// alone is chosen.
    fn is_shown(&self, label: &str) -> bool {
        match label {
            "Light theme" => self.shown.0,
            "Dark theme" => self.shown.1,
            _ => true,
        }
    }

    /// The control at a pixel of the window, if there is one.
    pub fn control_at(&self, x: f64, y: f64) -> Option<Control> {
        self.controls().into_iter().find(|(_, place)| place.contains(x, y)).map(|(control, _)| control)
    }

    /// Whether a pixel of the window is the card's.
    pub fn inside(&self, x: f64, y: f64) -> bool {
        self.card.contains(x, y)
    }

    /// The setting a control changes, and its new value, as the file says
    /// it; None for a control that changes none.
    pub fn change(&mut self, control: Control, settings: &Settings) -> Option<(&'static str, String)> {
        let look = Self::look(settings);
        let size = |size: f64| Some(("font-size", size.clamp(6.0, 72.0).to_string()));
        if let Some(kind @ (Values::Light | Values::Dark)) = Values::for_row(control)
            && theme::every().iter().filter(|t| t.is_dark() == (kind == Values::Dark)).count() == 1
        {
            self.open_values(kind, settings);
            return None;
        }
        // The theme of a kind before or after the one chosen, round.
        let step = |now: Theme, dark: bool, on: bool| {
            let themes: Vec<Theme> = theme::every().into_iter().filter(|theme| theme.is_dark() == dark).collect();
            let at = themes.iter().position(|theme| theme.name == now.name);
            let count = themes.len();
            match (at, on) {
                (Some(at), true) => themes[(at + 1) % count],
                (Some(at), false) => themes[(at + count - 1) % count],
                (None, _) => themes[0],
            }
        };
        match control {
            Control::Look(_) | Control::LightPrevious | Control::LightNext | Control::DarkPrevious | Control::DarkNext => {
                // A row of the kind not shown has no controls to change it.
                let (light, dark) = match (control, self.chosen) {
                    (Control::LightPrevious | Control::LightNext, (light, dark)) => (step(light, false, control == Control::LightNext), dark),
                    (Control::DarkPrevious | Control::DarkNext, (light, dark)) => (light, step(dark, true, control == Control::DarkNext)),
                    (_, chosen) => chosen,
                };
                self.chosen = (light, dark);
                let look = if let Control::Look(look) = control { look } else { look };
                Some(("theme", match look {
                    Look::Auto => format!("{}/{}", light.name, dark.name),
                    Look::Light => light.name.to_owned(),
                    Look::Dark => dark.name.to_owned(),
                }))
            }
            Control::FontPrevious | Control::FontNext => {
                let fonts = self.families();
                if fonts.len() == 1 {
                    self.open_values(Values::Font, settings);
                    return None;
                }
                let now = fonts.iter().position(|font| font.eq_ignore_ascii_case(&settings.font)).unwrap_or(0);
                let next = if control == Control::FontNext { (now + 1) % fonts.len() } else { (now + fonts.len() - 1) % fonts.len() };
                Some(("font", fonts[next].clone()))
            }
            Control::SizeDown => size(settings.font_size - 1.0),
            Control::SizeUp => size(settings.font_size + 1.0),
            Control::Sounds(on) => Some(("sounds", if on { "on" } else { "off" }.to_owned())),
            Control::Updates(mode) => Some(("updates", mode.name().to_owned())),
            Control::OptionPrevious | Control::OptionNext => {
                let count = settings::OPTION_KEYS.len();
                let now = settings::OPTION_KEYS.iter().position(|(key, _)| *key == settings.option).unwrap_or(0);
                let next = if control == Control::OptionNext { (now + 1) % count } else { (now + count - 1) % count };
                Some(("option", settings::OPTION_KEYS[next].1.to_owned()))
            }
            Control::Values(v)=>{self.open_values(v,settings);None}
            Control::Pick(i)=>self.pick(i,settings),
            Control::Apply => self.pick(self.selected_choice()?, settings),
            Control::Back => { self.picker = None; None }
            Control::Earlier | Control::Later=>{self.page(control==Control::Later);None}
            Control::Command | Control::Folder | Control::OpenFile | Control::Done => None,
        }
    }

    /// Where the screen is, a line each: the card, every control, every
    /// problem, by its line, what was not kept, with what is told of it,
    /// and the field being typed in, with whether all of it is selected
    /// or its caret is at its end, and what it says.
    pub fn describe(&self) -> String {
        let mut text = format!("setting card {}\n", self.card);
        for (control, place) in self.controls() {
            text += &format!("setting {} {place}\n", control.name());
        }
        if self.picker.is_some(){return text;}
        for (of, place, said) in &self.problems {
            match of {
                Told::Line(line) => text += &format!("problem {line} {place}\n"),
                Told::More => text += &format!("problem more {place}\n"),
                Told::Refused => text += &format!("problem refused {place} {said}\n"),
            }
        }
        if let (Some(typing), Some(place)) = (&self.typing, self.field_place()) {
            let state = if typing.selected { "selected" } else { "caret" };
            text += &format!("field {} {place} {state} {}\n", typing.field.name(), typing.text);
        }
        text
    }

    /// What the screen draws: the card over the window, which is not
    /// dimmed, so that what changes shows as it changes. The field being
    /// typed in shows `typed`, in a ring: behind it the selection while it
    /// is all selected, else the caret after it.
    pub fn marks<'a>(&'a self, theme: &Theme, typed: Option<Typed<'a>>, marks: &mut Vec<Mark<'a>>) {
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        let filled = |rect: Rect, radius: f64, color: Rgba| Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius: px(radius).max(0) as u16, color };
        let label = |text: Cow<'a, str>, style: Style, x: i32, y: i32, width: i32, align: Align, color| Mark::Label { text, style, x, y, width: width.max(0) as u16, align, color };
        let card = self.card;
        super::card::frame(card, self.scale, theme, marks);
        if self.picker.is_some(){self.draw_picker(theme,marks);return;}
        let left=self.foot.x;
        marks.push(label(Cow::Borrowed("Settings"), Style::Heading, left, card.y + px(size::TITLE_BASE), card.width - 2 * px(size::PAD), Align::Start, chrome.label));
        let [r, g, b] = chrome.chosen;
        let chosen_color = [r, g, b, 255];
        let done = self.done();
        marks.push(filled(done, size::CONTROL_RADIUS, chrome.rule));
        marks.push(label(Cow::Borrowed("Done"), Style::Entry, done.x, card.y + px(size::TITLE_BASE), done.width, Align::Center, chrome.status[1]));
        let mut typed = typed;
        for (name, place, row) in self.rows.iter().skip(self.offset).take(self.page_len) {
            let shown = self.is_shown(name);
            let text_color = if shown { chrome.label } else { chrome.secondary };
            let baseline = place.y + px(size::CONTROL_BASE);
            marks.push(label(Cow::Borrowed(name), Style::Entry, left, baseline, place.x-left-px(5.), Align::Start, chrome.secondary));
            if !shown {
                let hint = if *name == "Light theme" { "Use Auto or Light" } else { "Use Auto or Dark" };
                marks.push(label(Cow::Borrowed(hint), Style::Entry, place.x, baseline, place.width, Align::Center, chrome.secondary));
                continue;
            }
            let open = matches!(row, Row::Field(field, ..) if self.typing.as_ref().is_some_and(|typing| typing.field == *field));
            if open {
                // The ring, and the card's face again inside it, under the
                // track every control has.
                let (ring, [r, g, b], [cr, cg, cb]) = (px(size::RING).max(1), chrome.status[1], chrome.card);
                let around = Rect { x: place.x - ring, y: place.y - ring, width: place.width + 2 * ring, height: place.height + 2 * ring };
                marks.push(filled(around, size::CONTROL_RADIUS + size::RING, [r, g, b, 255]));
                marks.push(filled(*place, size::CONTROL_RADIUS, [cr, cg, cb, 255]));
            }
            marks.push(filled(*place, size::CONTROL_RADIUS, chrome.rule));
            match row {
                Row::Segments(segments) => {
                    let count = segments.len() as i32;
                    for (i, (_, text, chosen)) in segments.iter().enumerate() {
                        let (from, to) = (place.width * i as i32 / count, place.width * (i as i32 + 1) / count);
                        let segment = Rect { x: place.x + from, y: place.y, width: to - from, height: place.height };
                        if *chosen && shown {
                            let inset = px(size::INSET);
                            let inner = Rect { x: segment.x + inset, y: segment.y + inset, width: segment.width - 2 * inset, height: segment.height - 2 * inset };
                            marks.push(filled(inner, size::CONTROL_RADIUS - size::INSET, chosen_color));
                        }
                        let color = if *chosen && shown { chrome.label } else { chrome.secondary };
                        let text=if *text=="Automatic" && segment.width<px(71.){"Auto"}else{text};
                        marks.push(label(Cow::Borrowed(text), Style::Entry, segment.x, baseline, segment.width, Align::Center, color));
                    }
                }
                Row::Value(before, value, _) => {
                    let button = px(size::BUTTON).min(place.width / 3);
                    let (less, more) = if *before == Control::SizeDown { ("−", "+") } else { ("‹", "›") };
                    marks.push(label(Cow::Borrowed(less), Style::Entry, place.x, baseline, button, Align::Center, text_color));
                    marks.push(label(Cow::Borrowed(value), Style::Entry, place.x + button, baseline, place.width - 2 * button, Align::Center, text_color));
                    marks.push(label(Cow::Borrowed(more), Style::Entry, place.x + place.width - button, baseline, button, Align::Center, text_color));
                }
                Row::Field(_, value, empty) => {
                    let pad = px(size::FIELD_PAD);
                    let (x, room) = (place.x + pad, (place.width - 2 * pad).max(0));
                    let faint = |marks: &mut Vec<Mark<'a>>| marks.push(label(Cow::Borrowed(*empty), Style::Entry, x, baseline, room, Align::Start, chrome.secondary));
                    match if open { typed.take() } else { None } {
                        None if value.is_empty() => faint(marks),
                        None => marks.push(label(Cow::Borrowed(value.as_str()), Style::Entry, x, baseline, room, Align::Start, chrome.label)),
                        Some(Typed { text, width, selected }) => {
                            let Some(caret) = self.caret(width) else { continue };
                            let empty = text.is_empty();
                            if empty {
                                faint(marks);
                            } else {
                                if selected {
                                    let pad = px(size::SELECTION_PAD);
                                    let [r, g, b] = theme.selection;
                                    let behind = Rect { x: x - pad, y: caret.y, width: width.clamp(0, room) + 2 * pad, height: caret.height };
                                    marks.push(filled(behind, 3.0, [r, g, b, 255]));
                                }
                                marks.push(label(text, Style::Entry, x, baseline, room, Align::Start, chrome.label));
                            }
                            if !selected || empty {
                                let [r, g, b] = theme.cursor;
                                marks.push(filled(caret, 0.0, [r, g, b, 255]));
                            }
                        }
                    }
                }
            }
        }
        if let Some(Hit::Button(hover)) = self.hover
            && !hover.is_field()
            && let Some((_, area)) = self.controls().into_iter().find(|(control, _)| *control == hover)
        {
            let [r, g, b] = chrome.status[1];
            let opacity = if self.pressed == self.hover { 57 } else { 25 };
            marks.push(filled(area, size::CONTROL_RADIUS, [r, g, b, opacity]));
        }
        for (_, place, text) in &self.problems {
            marks.push(label(Cow::Borrowed(text), Style::Note, place.x, place.y + px(size::PROBLEM_BASE), place.width, Align::Start, chrome.status[4]));
        }
        let foot = self.foot;
        let link=if foot.width<px(320.){"Settings file"}else{"Open the settings file"};
        marks.push(label(Cow::Borrowed(link),Style::Entry,foot.x,foot.y+px(size::FOOT_BASE),foot.width/2,Align::Start,chrome.status[1]));
        if self.rows.len()>self.page_len{self.draw_pages(theme,marks);return;}
        let keys = if self.typing.is_some() { "return keeps · esc leaves" } else { "esc" };
        marks.push(label(Cow::Borrowed(keys), Style::Note, foot.x + foot.width / 2, foot.y + px(size::FOOT_BASE), foot.width / 2, Align::End, chrome.secondary));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::{DARK, LIGHT};
    use desktop::window::modifiers::{COMMAND, OPTION};

    /// A screen laid out over a window `size` pixels, two to a point,
    /// showing `settings` and a file with `problems` problems.
    fn screen(size: (usize, usize), settings: &Settings, problems: usize) -> SettingsScreen {
        let mut screen = SettingsScreen::new((LIGHT, DARK));
        screen.lay_out(size, 2.0, settings, &file_problems(problems));
        screen
    }

    fn file_problems(count: usize) -> Vec<settings::Problem> {
        (1..=count).map(|line| (line, "not a setting".to_owned())).collect()
    }

    /// The place of a control, by its name.
    fn place(screen: &SettingsScreen, name: &str) -> Rect {
        screen.controls().into_iter().find(|(control, _)| control.name() == name).unwrap_or_else(|| panic!("no control {name}")).1
    }

    /// What the screen tells under its rows.
    fn told(screen: &SettingsScreen) -> Vec<(Told, &str)> {
        screen.problems.iter().map(|(of, _, text)| (*of, text.as_str())).collect()
    }

    fn typing(screen: &SettingsScreen) -> (Control, &str, bool) {
        let typing = screen.typing().expect("a field being typed in");
        (typing.field, typing.text.as_str(), typing.selected)
    }

    /// The labels a screen draws, with their colors, and its rectangles.
    type Drawn<'a> = (Vec<(&'a str, [u8; 3])>, Vec<(Rect, Rgba)>);

    /// What the screen draws, with its open field showing `typed`, `width`
    /// pixels wide.
    fn drawn<'a>(screen: &'a SettingsScreen, theme: &Theme, typed: Option<(&'a str, i32)>) -> Drawn<'a> {
        let mut marks = Vec::new();
        let typed = typed.map(|(text, width)| Typed { text: Cow::Borrowed(text), width, selected: screen.typing().is_some_and(|typing| typing.selected) });
        screen.marks(theme, typed, &mut marks);
        let (mut labels, mut rects) = (Vec::new(), Vec::new());
        for mark in marks {
            match mark {
                Mark::Label { text: Cow::Borrowed(text), color, .. } => labels.push((text, color)),
                Mark::Rect { x, y, width, height, color, .. } => rects.push((Rect { x, y, width: i32::from(width), height: i32::from(height) }, color)),
                _ => {}
            }
        }
        (labels, rects)
    }

    #[test]
    fn every_setting_has_a_row_and_the_two_typed_are_fields_none_open() {
        let settings = Settings { command: "tmux new -A".into(), ..Settings::default() };
        let screen = screen((2200, 1400), &settings, 0);
        let rows: Vec<&str> = screen.rows.iter().map(|(label, _, _)| *label).collect();
        assert_eq!(
            rows,
            [
                "Appearance",
                "Light theme",
                "Dark theme",
                "Font",
                "Size",
                "Sounds",
                "Updates",
                if cfg!(target_os = "linux") { "Alt key" } else { "Option key" },
                "Command",
                "Folder"
            ]
        );
        // A field is one control, all its row's place, and none is open
        // until asked for.
        let (command, folder) = (place(&screen, "command"), place(&screen, "folder"));
        assert_eq!((command.width, command.height), (place(&screen, "sounds-on").width * 2, 52));
        assert_eq!((folder.x, folder.y - command.y), (command.x, 76));
        assert!(Control::Command.is_field() && Control::Folder.is_field() && !Control::OpenFile.is_field() && !Control::SizeUp.is_field());
        assert_eq!(screen.typing(), None);
        assert_eq!((screen.text_room(), screen.caret(10)), (None, None));
        assert!(!screen.describe().contains("field "), "{}", screen.describe());
        // Each shows what its setting says; nothing is typed in either, and
        // a click on one changes no setting by itself.
        let (labels, rects) = drawn(&screen, &DARK, None);
        assert!(labels.contains(&("tmux new -A", DARK.chrome.label)) && labels.contains(&("~", DARK.chrome.label)), "{labels:?}");
        assert!(labels.contains(&("esc", DARK.chrome.secondary)) && !labels.iter().any(|(text, _)| text.starts_with("return")), "{labels:?}");
        let [r, g, b] = DARK.chrome.status[1];
        assert!(!rects.iter().any(|(_, color)| *color == [r, g, b, 255]), "a ring with no field open");
        let mut screen = screen;
        assert_eq!((screen.change(Control::Command, &settings), screen.change(Control::Folder, &settings)), (None, None));
        // With no command, the field says faintly what runs then.
        screen.lay_out((2200, 1400), 2.0, &Settings::default(), &[]);
        let (labels, _) = drawn(&screen, &DARK, None);
        assert!(labels.contains(&("Login shell", DARK.chrome.secondary)), "{labels:?}");
    }

    #[test]
    fn a_field_opens_with_all_it_says_selected_and_is_typed_in_as_the_card_that_names_a_terminal() {
        let settings = Settings { command: "fish -l".into(), folder: "/".into(), ..Settings::default() };
        let mut screen = screen((2200, 1400), &settings, 0);
        // Nothing typed, deleted or kept goes anywhere while no field is open.
        assert!(!screen.type_in("x") && !screen.leave() && !screen.click(Some(Control::Command)) && !screen.click(None));
        assert_eq!(screen.selected(), None);
        screen.delete(0);
        screen.deselect();
        screen.select_all();
        assert_eq!((screen.keep(&settings), screen.typing()), (Kept::Nothing, None));
        // No control but a field opens one.
        screen.open(Control::OpenFile, &settings);
        screen.open(Control::SizeUp, &settings);
        assert_eq!(screen.typing(), None);
        screen.open(Control::Command, &settings);
        assert_eq!(typing(&screen), (Control::Command, "fish -l", true));
        assert_eq!(screen.typing().unwrap().other(), Control::Folder);
        // All of it selected is what Copy copies.
        assert_eq!(screen.selected(), Some("fish -l"));
        // What is typed first replaces it, and then goes at the end: only
        // the first line, and no control character.
        assert!(screen.type_in("tm"));
        assert!(screen.type_in("ux\tnew\nsecond line"));
        assert_eq!(typing(&screen), (Control::Command, "tmuxnew", false));
        assert_eq!(screen.selected(), None, "nothing is selected, so nothing is copied");
        assert!(!screen.type_in("") && !screen.type_in("\n") && !screen.type_in("\u{1b}"));
        assert_eq!(typing(&screen), (Control::Command, "tmuxnew", false));
        // Delete takes a character, with Option a word, with Command all.
        assert!(screen.type_in(" -A main"));
        screen.delete(0);
        assert_eq!(typing(&screen).1, "tmuxnew -A mai");
        screen.delete(OPTION);
        assert_eq!(typing(&screen).1, "tmuxnew -A ");
        screen.delete(COMMAND);
        assert_eq!(typing(&screen), (Control::Command, "", false));
        // Selected again, all of it goes with one delete, or is replaced;
        // an arrow, or a click on the field, keeps it and types after it.
        screen.select_all();
        assert_eq!(screen.selected(), None, "all of nothing is nothing to copy");
        assert!(screen.type_in("zsh"));
        screen.select_all();
        assert_eq!(typing(&screen), (Control::Command, "zsh", true));
        assert_eq!(screen.selected(), Some("zsh"));
        screen.delete(0);
        assert_eq!(typing(&screen), (Control::Command, "", false));
        assert!(screen.type_in("zsh"));
        screen.select_all();
        screen.deselect();
        assert!(screen.type_in(" -l"));
        assert_eq!(typing(&screen), (Control::Command, "zsh -l", false));
        screen.select_all();
        assert!(screen.click(Some(Control::Command)), "the selection went");
        assert_eq!(typing(&screen), (Control::Command, "zsh -l", false));
        assert!(!screen.click(Some(Control::Command)), "nothing changed");
        // Opened again while open, it stays as it is.
        screen.open(Control::Command, &settings);
        assert_eq!(typing(&screen), (Control::Command, "zsh -l", false));
        // A click anywhere else leaves it, its setting as it was; so does
        // the other field opened, which says what its own setting does.
        assert!(screen.click(Some(Control::Folder)));
        assert_eq!(screen.typing(), None);
        screen.open(Control::Folder, &settings);
        assert_eq!(typing(&screen), (Control::Folder, "/", true));
        assert_eq!(screen.typing().unwrap().other(), Control::Command);
        screen.open(Control::Command, &settings);
        assert_eq!(typing(&screen), (Control::Command, "fish -l", true));
        assert!(screen.click(None));
        assert_eq!(screen.typing(), None);
        screen.open(Control::Command, &settings);
        assert!(screen.click(Some(Control::Sounds(false))), "a click on another control leaves it too");
        assert_eq!(screen.typing(), None);
        screen.open(Control::Folder, &settings);
        assert!(screen.leave());
        assert_eq!(screen.typing(), None);
    }

    #[test]
    fn a_field_keeps_what_the_settings_take_and_tells_what_they_do_not_staying_open() {
        let size = (2200, 1400);
        let settings = Settings { command: "fish".into(), ..Settings::default() };
        let mut screen = screen(size, &settings, 2);
        // What it says already is nothing to keep: the field closes.
        screen.open(Control::Command, &settings);
        assert_eq!((screen.keep(&settings), screen.typing()), (Kept::Nothing, None));
        screen.open(Control::Command, &settings);
        screen.deselect();
        assert!(screen.type_in("  "));
        assert_eq!((screen.keep(&settings), screen.typing()), (Kept::Nothing, None), "the spaces at its ends are not its");
        // What the settings take is the file's to say, without the spaces
        // at its ends; the field stays as it is until the file says so,
        // and is left then.
        screen.open(Control::Command, &settings);
        assert!(screen.type_in("  /bin/zsh -l "));
        assert_eq!(screen.keep(&settings), Kept::Change("command", "/bin/zsh -l".into()));
        assert_eq!(typing(&screen), (Control::Command, "  /bin/zsh -l ", false));
        assert!(screen.leave());
        assert_eq!(screen.typing(), None);
        // Nothing at all is the login shell.
        screen.open(Control::Command, &settings);
        screen.delete(0);
        assert_eq!(screen.keep(&settings), Kept::Change("command", String::new()));
        // What the file could not be written with is told as what the
        // settings would not take: the field stays open, nothing selected.
        screen.select_all();
        screen.refuse("cannot write the settings: no room".into());
        assert_eq!(typing(&screen), (Control::Command, "", false));
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!(told(&screen)[0], (Told::Refused, "Not kept: cannot write the settings: no room"));
        // A click on the field leaves that told; one anywhere else takes
        // it back with the field.
        assert!(!screen.click(Some(Control::Command)));
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!(told(&screen).len(), 3);
        assert!(screen.click(Some(Control::Folder)));
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!((told(&screen).len(), screen.typing()), (2, None));
        // With no field open, what a control chose that the file could not
        // be written with is told too, until the next click or field.
        screen.refuse("cannot write the settings: no room".into());
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!((told(&screen)[0].0, screen.typing()), (Told::Refused, None));
        assert!(screen.click(Some(Control::Sounds(true))), "what was told is told no more");
        assert!(!screen.click(Some(Control::Sounds(true))));
        screen.refuse("cannot write the settings: no room".into());
        assert!(screen.leave() && !screen.leave());
        screen.refuse("cannot write the settings: no room".into());
        screen.open(Control::Folder, &settings);
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!((told(&screen).len(), typing(&screen)), (2, (Control::Folder, "~", true)));
        screen.leave();
        // What they would not take is told first under the rows, before
        // the file's problems, and the field stays open, nothing selected,
        // to be put right.
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        let (card, command) = (screen.card, place(&screen, "command"));
        assert_eq!(told(&screen), [(Told::Line(1), "Line 1: not a setting"), (Told::Line(2), "Line 2: not a setting")]);
        screen.open(Control::Command, &settings);
        assert!(screen.type_in("/nowhere/at/all -l"));
        assert_eq!(screen.keep(&settings), Kept::Refused);
        assert_eq!(typing(&screen), (Control::Command, "/nowhere/at/all -l", false));
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!(
            told(&screen),
            [
                (Told::Refused, "Not kept: /nowhere/at/all is not executable on this computer"),
                (Told::Line(1), "Line 1: not a setting"),
                (Told::Line(2), "Line 2: not a setting")
            ]
        );
        // The card is a line taller for it, downwards: the rows stay where
        // they are as it comes, and as it goes.
        assert_eq!((screen.card.height - card.height, screen.card.y), (36, card.y));
        assert_eq!(place(&screen, "command"), command);
        let described = screen.describe();
        assert!(
            described.lines().any(|line| line.starts_with("problem refused ")
                && line.ends_with(" Not kept: /nowhere/at/all is not executable on this computer")),
            "{described}"
        );
        assert!(described.contains("\nfield command "), "{described}");
        // Still not taken, it is told again, as it is now.
        assert!(screen.type_in("x"));
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!(told(&screen).len(), 2, "what is typed takes back what was told");
        assert_eq!(screen.keep(&settings), Kept::Refused);
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!(told(&screen)[0], (Told::Refused, "Not kept: /nowhere/at/all is not executable on this computer"));
        // A delete takes it back too, and so does leaving the field.
        screen.delete(0);
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!((told(&screen).len(), typing(&screen).1), (2, "/nowhere/at/all -l"));
        assert_eq!(screen.keep(&settings), Kept::Refused);
        assert!(screen.leave());
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!((told(&screen).len(), screen.typing()), (2, None));
        // And so does opening a field, the other or the same again.
        screen.open(Control::Command, &settings);
        assert!(screen.type_in("'"));
        assert_eq!(screen.keep(&settings), Kept::Refused);
        screen.open(Control::Folder, &settings);
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!((told(&screen).len(), typing(&screen)), (2, (Control::Folder, "~", true)));
        // Put right, it is kept, and nothing is told of it any more.
        assert!(screen.type_in("nowhere"));
        assert_eq!(screen.keep(&settings), Kept::Refused);
        screen.delete(COMMAND);
        assert!(screen.type_in(" / "));
        assert_eq!(screen.keep(&settings), Kept::Change("folder", "/".into()));
        screen.lay_out(size, 2.0, &settings, &file_problems(2));
        assert_eq!(told(&screen).len(), 2);
        screen.leave();
        // A folder field that says nothing is the home folder, as by
        // default: nothing to keep where the setting says so already.
        screen.open(Control::Folder, &settings);
        screen.delete(0);
        assert_eq!(screen.keep(&settings), Kept::Nothing);
        let elsewhere = Settings { folder: "/".into(), ..Settings::default() };
        screen.open(Control::Folder, &elsewhere);
        screen.delete(0);
        assert_eq!(screen.keep(&elsewhere), Kept::Change("folder", "~".into()));
        screen.leave();
        // A setting that says what the settings would take no more, as a
        // folder that has gone, is nothing to keep while it is not changed.
        let gone = Settings { folder: "/nowhere/at/all".into(), ..Settings::default() };
        screen.open(Control::Folder, &gone);
        assert_eq!((screen.keep(&gone), screen.typing()), (Kept::Nothing, None));
        screen.open(Control::Folder, &gone);
        assert!(screen.type_in("/nowhere/at"));
        assert_eq!(screen.keep(&gone), Kept::Refused);
        assert_eq!(typing(&screen), (Control::Folder, "/nowhere/at", false));
        // What was told of a field goes with it when it is left as saying
        // nothing new: as when the settings came to say, by the file, what
        // the App could not write there.
        screen.open(Control::Command, &settings);
        assert!(screen.type_in("cat"));
        screen.refuse("cannot write the settings: no room".into());
        let said = Settings { command: "cat".into(), ..Settings::default() };
        assert_eq!((screen.keep(&said), screen.typing()), (Kept::Nothing, None));
        screen.lay_out(size, 2.0, &said, &file_problems(2));
        assert_eq!(told(&screen).len(), 2);
    }

    #[test]
    fn what_a_field_said_that_was_not_kept_is_always_told_however_many_problems_the_file_has() {
        let settings = Settings::default();
        let mut screen = screen((2200, 1400), &settings, 30);
        assert_eq!(told(&screen), [(Told::Line(1), "Line 1: not a setting"), (Told::Line(2), "Line 2: not a setting"), (Told::More, "And 28 more: the file tells them all.")]);
        let card = screen.card;
        screen.open(Control::Folder, &settings);
        assert!(screen.type_in("code"));
        assert_eq!(screen.keep(&settings), Kept::Refused);
        screen.lay_out((2200, 1400), 2.0, &settings, &file_problems(30));
        let lines = told(&screen);
        assert!(lines[0].0 == Told::Refused && lines[0].1.starts_with("Not kept: folder is ~, a path from it"), "{lines:?}");
        assert_eq!(lines[1..], [(Told::Line(1), "Line 1: not a setting"), (Told::More, "And 29 more: the file tells them all.")]);
        assert_eq!(screen.card, card, "no taller than with the file's alone");
        // With two of the file's, all three fit; with none, it is told alone.
        screen.lay_out((2200, 1400), 2.0, &settings, &file_problems(2));
        assert_eq!(told(&screen).iter().map(|(of, _)| *of).collect::<Vec<_>>(), [Told::Refused, Told::Line(1), Told::Line(2)]);
        screen.lay_out((2200, 1400), 2.0, &settings, &[]);
        assert_eq!(told(&screen).iter().map(|(of, _)| *of).collect::<Vec<_>>(), [Told::Refused]);
        let described = screen.describe();
        assert_eq!(described.lines().filter(|line| line.starts_with("problem ")).count(), 1, "{described}");
        assert!(described.contains("\nproblem refused "), "{described}");
    }

    #[test]
    fn the_rows_stay_where_they_are_as_what_was_not_kept_comes_and_goes_while_the_window_has_room() {
        let settings = Settings::default();
        let tops = |screen: &SettingsScreen| screen.rows.iter().map(|(_, place, _)| place.y).collect::<Vec<i32>>();
        let refused = |size: (usize, usize), problems: usize| {
            let mut screen = screen(size, &settings, problems);
            screen.refuse("no".into());
            screen.lay_out(size, 2.0, &settings, &file_problems(problems));
            screen
        };
        // With room under the card, its line is added downwards: a gap and
        // a line where nothing was told, a line where the file's problems
        // were, nothing where they fill the lines there are.
        for (problems, taller) in [(0, 12 + 36), (1, 36), (2, 36), (3, 0), (30, 0)] {
            let (calm, told) = (screen((2200, 1400), &settings, problems), refused((2200, 1400), problems));
            assert_eq!((told.card.y, told.card.height - calm.card.height), (calm.card.y, taller), "{problems} problems");
            assert_eq!(tops(&told), tops(&calm), "{problems} problems");
            assert_eq!(told.foot.y - calm.foot.y, taller, "{problems} problems");
        }
        // With less room under the card than the line takes, the card is
        // as much higher as it must be, and no more: it ends where the
        // window does.
        let (calm, told) = (screen((1400, 1000), &settings, 0), refused((1400, 1000), 0));
        assert_eq!((calm.card.y, calm.card.height), (32, 936));
        assert_eq!((told.card.y, told.card.height), (16, 984));
        assert_eq!(tops(&told)[0], tops(&calm)[0] - 16);
        // In a window too short for the rows as they are with the line,
        // they draw closer, and the card ends where the window does still.
        let (calm, told) = (screen((1400, 960), &settings, 0), refused((1400, 960), 0));
        assert_eq!((calm.card.y, calm.card.height), (12, 936));
        assert_eq!((told.card.y, told.card.height), (6, 954));
        assert!(tops(&told).windows(2).all(|pair| pair[1] - pair[0] == 73), "{:?}", tops(&told));
        // The shorter window retains the validation line and footer,
        // and the rest of the settings are accessible on another page.
        let tiny=refused((1400,600),0);
        assert!(tiny.foot.y+tiny.foot.height<=600);
        assert_eq!(tiny.problems[0].0,Told::Refused);
        assert!(tiny.describe().contains("setting next-page "));
    }

    #[test]
    fn the_rows_draw_closer_in_a_window_too_short_for_them_as_far_as_their_controls_let_them() {
        let settings = Settings::default();
        let tops = |screen: &SettingsScreen| screen.rows.iter().map(|(_, place, _)| place.y).collect::<Vec<i32>>();
        // With room, a row is 38 points: 76 pixels.
        let roomy = screen((2200, 1400), &settings, 30);
        assert!(tops(&roomy).windows(2).all(|pair| pair[1] - pair[0] == 76), "{:?}", tops(&roomy));
        assert_eq!(roomy.card.height, 88 + 760 + 12 + 3 * 36 + 88);
        assert_eq!(roomy.card.y, (1400 - roomy.card.height) / 2);
        // In a window 480 points high, with three lines of problems, the
        // rows are closer, and the card fits.
        let short = screen((1400, 960), &settings, 30);
        assert!(tops(&short).windows(2).all(|pair| pair[1] - pair[0] == 66), "{:?}", tops(&short));
        assert_eq!((short.card.height, short.card.y), (956, 2));
        assert!(short.foot.y + short.foot.height == short.card.y + short.card.height);
        // Each control in the middle of its row's height: under the title,
        // 7 pixels of the row's 66 above its 52, and as much below.
        assert_eq!(tops(&short)[0], short.card.y + 88 + 7);
        assert_eq!(told(&short).len(), 3);
        assert_eq!(short.problems[0].1.y, tops(&short)[9] + 52 + 7 + 12, "the lines begin a gap under the last row");
        assert_eq!(tops(&roomy)[0], roomy.card.y + 88 + 12);
        // Without problems it has room for them as they are.
        let short = screen((1400, 960), &settings, 0);
        assert!(tops(&short).windows(2).all(|pair| pair[1] - pair[0] == 76), "{:?}", tops(&short));
        assert_eq!((short.card.height, short.card.y), (936, 12));
        // In one shorter yet, they are never closer than 30 points: a
        // control's 26 and 4 between. Only whole rows are visible at the bottom.
        for height in [700, 400, 0] {
            let tiny = screen((1400, height), &settings, 30);
            let rows = tops(&tiny);
            assert!(rows.windows(2).all(|pair| pair[1] - pair[0] == 60), "{rows:?}");
            assert!(tiny.card.y>=0 && tiny.card.y+tiny.card.height<=height as i32);
            assert!(tiny.page_len<tiny.rows.len());
            assert!(tiny.rows.iter().all(|(_, place, _)| place.height == 52), "a control keeps its height");
        }
    }

    #[test]
    fn an_open_field_is_drawn_in_a_ring_with_its_selection_or_its_caret() {
        let settings = Settings { command: "fish".into(), ..Settings::default() };
        let mut screen = screen((2200, 1400), &settings, 0);
        let field = place(&screen, "command");
        let (x, room) = (field.x + 18, field.width - 36);
        for theme in [&LIGHT, &DARK] {
            screen.leave();
            screen.open(Control::Command, &settings);
            assert_eq!(screen.text_room(), Some((x, room)));
            // The caret: a point and a half wide, sixteen high, in the
            // middle of the field's height, after the text; never past the
            // room the text has.
            assert_eq!(screen.caret(60), Some(Rect { x: x + 60, y: field.y + 10, width: 3, height: 32 }));
            assert_eq!(screen.caret(room + 400).unwrap().x, x + room);
            assert_eq!(screen.caret(-5).unwrap().x, x);
            let ring = { let [r, g, b] = theme.chrome.status[1]; [r, g, b, 255] };
            let face = { let [r, g, b] = theme.chrome.card; [r, g, b, 255] };
            let selection = { let [r, g, b] = theme.selection; [r, g, b, 255] };
            let caret = { let [r, g, b] = theme.cursor; [r, g, b, 255] };
            // All selected: the ring around the field, the card's face
            // inside it under the track, the selection behind the text,
            // and no caret.
            let (labels, rects) = drawn(&screen, theme, Some(("fish", 60)));
            let around = Rect { x: field.x - 3, y: field.y - 3, width: field.width + 6, height: field.height + 6 };
            let at = |wanted: Rect, color: Rgba| rects.iter().position(|&(rect, c)| rect == wanted && c == color);
            let (ring_at, face_at, track_at) = (at(around, ring), at(field, face), at(field, theme.chrome.rule));
            assert!(ring_at.is_some() && ring_at < face_at && face_at < track_at, "{ring_at:?} {face_at:?} {track_at:?}");
            assert!(at(Rect { x: x - 4, y: field.y + 10, width: 68, height: 32 }, selection).is_some(), "{rects:?}");
            assert!(!rects.iter().any(|&(rect, color)| color == caret && rect.width == 3), "a caret beside a selection");
            assert!(labels.contains(&("fish", theme.chrome.label)), "{labels:?}");
            assert!(labels.contains(&("return keeps · esc leaves", theme.chrome.secondary)) && !labels.iter().any(|(text, _)| *text == "esc"), "{labels:?}");
            // The other field has no ring, and shows what its setting says.
            let folder = place(&screen, "folder");
            assert!(!rects.iter().any(|&(rect, color)| color == ring && rect.y == folder.y - 3), "a ring around the field not open");
            assert!(labels.contains(&("~", theme.chrome.label)), "{labels:?}");
            // Nothing selected: the caret after the text, and no selection.
            screen.deselect();
            let (_, rects) = drawn(&screen, theme, Some(("fish", 60)));
            assert!(rects.contains(&(Rect { x: x + 60, y: field.y + 10, width: 3, height: 32 }, caret)), "{rects:?}");
            assert!(!rects.iter().any(|&(rect, color)| color == selection && rect.height == 32), "a selection beside a caret");
            // Saying nothing: faintly what runs then, and the caret before
            // it, selected or not.
            for selected in [false, true] {
                screen.delete(COMMAND);
                if selected {
                    screen.select_all();
                }
                let (labels, rects) = drawn(&screen, theme, Some(("", 0)));
                assert!(labels.contains(&("Login shell", theme.chrome.secondary)) && !labels.iter().any(|(text, _)| *text == "fish"), "{labels:?}");
                assert!(rects.contains(&(Rect { x, y: field.y + 10, width: 3, height: 32 }, caret)), "{rects:?}");
                assert!(!rects.iter().any(|&(rect, color)| color == selection && rect.height == 32), "nothing is there to select");
            }
        }
        // The folder's field, open and emptied, says faintly where an
        // empty one starts.
        screen.open(Control::Folder, &settings);
        screen.delete(0);
        let (labels, rects) = drawn(&screen, &DARK, Some(("", 0)));
        assert!(labels.contains(&("~", DARK.chrome.secondary)) && labels.contains(&("fish", DARK.chrome.label)), "{labels:?}");
        let folder = place(&screen, "folder");
        let [r, g, b] = DARK.chrome.status[1];
        assert!(rects.iter().any(|&(rect, color)| color == [r, g, b, 255] && rect.y == folder.y - 3));
        assert!(!rects.iter().any(|&(rect, color)| color == [r, g, b, 255] && rect.y == field.y - 3));
        assert_eq!(screen.text_room(), Some((folder.x + 18, room)));
        // It is described with what it says, last, after whether all of it
        // is selected.
        assert!(screen.type_in("~/my code"));
        assert!(screen.describe().ends_with(&format!("field folder {folder} caret ~/my code\n")), "{}", screen.describe());
        screen.select_all();
        assert!(screen.describe().ends_with(&format!("field folder {folder} selected ~/my code\n")), "{}", screen.describe());
    }
}
