//! The settings screen: a card over the window with the settings most
//! often changed. A change is written to the settings file, its own line
//! and no other, as a person would write it, and applied at once.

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
    /// A setting's row, and the labels' column.
    pub const ROW: f64 = 38.0;
    pub const LABEL: f64 = 100.0;
    /// A control: its height, its corners, its text's baseline, and the
    /// width of a button at either end of a value.
    pub const CONTROL: f64 = 26.0;
    pub const CONTROL_RADIUS: f64 = 7.0;
    pub const CONTROL_BASE: f64 = 17.5;
    pub const BUTTON: f64 = 32.0;
    /// How far the chosen segment sits inside its track.
    pub const INSET: f64 = 2.0;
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
    OpenFile,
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
            Control::OpenFile => "open-file",
        })
    }
}

/// What Option does, as the settings screen tells it.
fn option_label(option: macos::appkit::OptionKey) -> &'static str {
    use macos::appkit::OptionKey;
    match option {
        OptionKey::AltOnUsLayouts => "Automatic",
        OptionKey::Types => "Characters",
        OptionKey::Alt => "Alt",
        OptionKey::LeftAlt => "Left Alt",
        OptionKey::RightAlt => "Right Alt",
    }
}

/// A row's control: segments to choose one of, or a value with a button
/// at either end.
enum Row {
    Segments(Vec<(Control, &'static str, bool)>),
    Value(Control, String, Control),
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
    /// The file's problems: the line each is on (None for the line that
    /// counts those not shown), its place, what it says.
    problems: Vec<(Option<usize>, Rect, String)>,
    foot: Rect,
    /// Whether the light theme can be chosen, and the dark one: each not
    /// while the other alone is.
    shown: (bool, bool),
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
        let card_width = px(size::WIDTH).min(width - 2 * px(size::PAD)).max(0);
        let rows: Vec<(&'static str, Row)> = vec![
            ("Appearance", Row::Segments([(Look::Auto, "Auto"), (Look::Light, "Light"), (Look::Dark, "Dark")].into_iter().map(|(choice, text)| (Control::Look(choice), text, look == choice)).collect())),
            ("Light theme", Row::Value(Control::LightPrevious, self.chosen.0.label().to_owned(), Control::LightNext)),
            ("Dark theme", Row::Value(Control::DarkPrevious, self.chosen.1.label().to_owned(), Control::DarkNext)),
            ("Font", Row::Value(Control::FontPrevious, settings.font.clone(), Control::FontNext)),
            ("Size", Row::Value(Control::SizeDown, format!("{} pt", settings.font_size), Control::SizeUp)),
            ("Sounds", Row::Segments(vec![(Control::Sounds(true), "On", settings.sounds), (Control::Sounds(false), "Off", !settings.sounds)])),
            ("Updates", Row::Segments([(Mode::Download, "Automatic"), (Mode::Check, "Ask"), (Mode::Off, "Off")].into_iter().map(|(mode, text)| (Control::Updates(mode), text, settings.updates == mode)).collect())),
            ("Option key", Row::Value(Control::OptionPrevious, option_label(settings.option).to_owned(), Control::OptionNext)),
        ];
        let shown = problems.len().min(size::MOST_PROBLEMS);
        let problems_height = if problems.is_empty() { 0 } else { px(size::PROBLEMS_GAP) + px(size::PROBLEM) * shown as i32 };
        let card_height = px(size::TITLE) + px(size::ROW) * rows.len() as i32 + problems_height + px(size::FOOT);
        self.card = Rect { x: (width - card_width) / 2, y: ((height - card_height) / 2).max(0), width: card_width, height: card_height };
        let left = self.card.x + px(size::PAD);
        let control_x = left + px(size::LABEL);
        let control_width = (self.card.x + card_width - px(size::PAD) - control_x).max(0);
        let mut y = self.card.y + px(size::TITLE);
        self.rows = rows
            .into_iter()
            .map(|(label, row)| {
                let place = Rect { x: control_x, y: y + (px(size::ROW) - px(size::CONTROL)) / 2, width: control_width, height: px(size::CONTROL) };
                y += px(size::ROW);
                (label, place, row)
            })
            .collect();
        if !problems.is_empty() {
            y += px(size::PROBLEMS_GAP);
        }
        let mut place = || {
            let place = Rect { x: left, y, width: card_width - 2 * px(size::PAD), height: px(size::PROBLEM) };
            y += px(size::PROBLEM);
            place
        };
        let told = if problems.len() > size::MOST_PROBLEMS { size::MOST_PROBLEMS - 1 } else { problems.len() };
        self.problems = problems[..told].iter().map(|(line, problem)| (Some(*line), place(), format!("Line {line}: {problem}"))).collect();
        if told < problems.len() {
            let more = problems.len() - told;
            self.problems.push((None, place(), format!("And {more} more: the file tells them all.")));
        }
        self.foot = Rect { x: left, y, width: card_width - 2 * px(size::PAD), height: px(size::FOOT) };
    }

    /// Every control, and its place: a segment, a button, the link.
    fn controls(&self) -> Vec<(Control, Rect)> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let mut controls = Vec::new();
        for (label, place, row) in &self.rows {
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
                    controls.push((*after, Rect { x: place.x + place.width - button, width: button, ..*place }));
                }
            }
        }
        let link = Rect { y: self.foot.y + px(size::FOOT_BASE) - px(15.0), height: px(20.0), width: px(170.0).min(self.foot.width), ..self.foot };
        controls.push((Control::OpenFile, link));
        controls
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
                let fonts = self.fonts.get_or_insert_with(|| {
                    let mut fonts = macos::font::monospaced_families().unwrap_or_default();
                    fonts.retain(|font| !font.eq_ignore_ascii_case(settings::SYSTEM_FONT));
                    fonts.insert(0, settings::SYSTEM_FONT.to_owned());
                    fonts
                });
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
            Control::OpenFile => None,
        }
    }

    /// Where the screen is, a line each: the card, every control, every
    /// problem, by its line.
    pub fn describe(&self) -> String {
        let mut text = format!("setting card {}\n", self.card);
        for (control, place) in self.controls() {
            text += &format!("setting {} {place}\n", control.name());
        }
        for (line, place, _) in &self.problems {
            match line {
                Some(line) => text += &format!("problem {line} {place}\n"),
                None => text += &format!("problem more {place}\n"),
            }
        }
        text
    }

    /// What the screen draws: the card over the window, which is not
    /// dimmed, so that what changes shows as it changes.
    pub fn marks<'a>(&'a self, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        let filled = |rect: Rect, radius: f64, color: Rgba| Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius: px(radius).max(0) as u16, color };
        let label = |text: Cow<'a, str>, style: Style, x: i32, y: i32, width: i32, align: Align, color| Mark::Label { text, style, x, y, width: width.max(0) as u16, align, color };
        let card = self.card;
        super::card::frame(card, self.scale, theme, marks);
        let left = card.x + px(size::PAD);
        marks.push(label(Cow::Borrowed("Settings"), Style::Heading, left, card.y + px(size::TITLE_BASE), card.width - 2 * px(size::PAD), Align::Start, chrome.label));
        let [r, g, b] = chrome.chosen;
        let chosen_color = [r, g, b, 255];
        for (name, place, row) in &self.rows {
            let shown = self.is_shown(name);
            let text_color = if shown { chrome.label } else { chrome.secondary };
            let baseline = place.y + px(size::CONTROL_BASE);
            marks.push(label(Cow::Borrowed(name), Style::Entry, left, baseline, px(size::LABEL) - px(8.0), Align::Start, chrome.secondary));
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
            }
        }
        for (_, place, text) in &self.problems {
            marks.push(label(Cow::Borrowed(text), Style::Note, place.x, place.y + px(size::PROBLEM_BASE), place.width, Align::Start, chrome.status[4]));
        }
        let foot = self.foot;
        marks.push(label(Cow::Borrowed("Open the settings file"), Style::Entry, foot.x, foot.y + px(size::FOOT_BASE), foot.width / 2, Align::Start, chrome.status[1]));
        marks.push(label(Cow::Borrowed("esc"), Style::Note, foot.x + foot.width / 2, foot.y + px(size::FOOT_BASE), foot.width / 2, Align::End, chrome.secondary));
    }
}

