//! The settings card: every setting in three groups, a row each, its
//! control at the right. A change is written to the settings file at once,
//! its own line and no other, as a person would write it, and the window
//! behind shows it. What a new Terminal runs and where it starts are typed:
//! what a field says is kept when it loses the keyboard, on Return and when
//! the card closes; Escape leaves it as its setting was. What the settings
//! would not take is said in red under its row, as is what is wrong in the
//! file.
use super::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    multiline, picker,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{TextField, visible},
    theme::{self, Theme},
    updater::Mode,
};
use crate::settings::{self, Problem, Settings};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, OptionKey, Pointer, View, modifiers};
use std::fmt::Write as _;

/// How the App looks: as macOS does, or always light, or always dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Auto,
    Light,
    Dark,
}

/// A control of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The Esc beside the title.
    Close,
    Look(Look),
    /// The theme while the system is light, and while it is dark.
    Light,
    Dark,
    Font,
    Smaller,
    Larger,
    /// The fields: what a new Terminal runs, and where it starts.
    Command,
    Folder,
    Option,
    /// The bar at the window's bottom, on or off.
    Bar,
    Sounds,
    /// Whether agents at work keep the computer awake.
    Awake,
    Updates,
    OpenAs,
    /// The Agents card, where each computer's profiles are set up.
    Profiles,
    Agents,
    File,
}

/// What the window is to do after an event.
#[derive(Debug, Default, PartialEq)]
pub enum Outcome {
    #[default]
    Stay,
    Close,
    /// The native menu of a control, under it.
    Menu(Part, Rect),
    /// The question about setting up the agents, over the card.
    Agents,
    /// The Agents card.
    Profiles,
    /// The settings file, in the editor the system has for it.
    File,
}

/// What an event asks of the window: settings to write, in order and as
/// the file says them, then the rest. A setting that cannot be written
/// stops what comes after it.
#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub writes: Vec<(&'static str, String)>,
    pub then: Outcome,
}

impl From<Outcome> for Answer {
    fn from(then: Outcome) -> Self {
        Answer { writes: Vec::new(), then }
    }
}

/// What the settings say now, and the themes chosen last of each kind.
pub struct Now<'a> {
    pub settings: &'a Settings,
    pub chosen: (Theme, Theme),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Theme,
    Light,
    Dark,
    Font,
    Size,
    Bar,
    Command,
    Folder,
    Option,
    Sounds,
    Awake,
    Updates,
    OpenAs,
    Agents,
}

const GROUPS: [(&str, &[Row]); 3] = [
    ("Look", &[Row::Theme, Row::Light, Row::Dark, Row::Font, Row::Size, Row::Bar]),
    ("Terminal", &[Row::Command, Row::Folder, Row::Option]),
    ("Moonship", &[Row::Sounds, Row::Awake, Row::Updates, Row::OpenAs, Row::Agents]),
];

impl Row {
    fn label(self) -> &'static str {
        match self {
            Row::Theme => "Theme",
            Row::Light => "When light",
            Row::Dark => "When dark",
            Row::Font => "Font",
            Row::Size => "Text size",
            Row::Bar => "Bar at the bottom",
            Row::Command => "Runs",
            Row::Folder => "Opens in",
            Row::Option if cfg!(target_os = "linux") => "Alt key",
            Row::Option => "Option key",
            Row::Sounds => "Sounds",
            Row::Awake => "Keep awake while agents work",
            Row::Updates => "Updates",
            Row::OpenAs => "Agents open as",
            Row::Agents => "Agents",
        }
    }

    /// The row a setting of the file is shown in.
    fn named(name: &str) -> Option<Row> {
        Some(match name {
            "theme" => Row::Theme,
            "font" => Row::Font,
            "font-size" => Row::Size,
            "bar" => Row::Bar,
            "command" => Row::Command,
            "folder" => Row::Folder,
            "option" => Row::Option,
            "sounds" => Row::Sounds,
            "awake" => Row::Awake,
            "updates" => Row::Updates,
            "agents-open-as" => Row::OpenAs,
            _ => return None,
        })
    }

    fn of(part: Part) -> Option<Row> {
        Some(match part {
            Part::Look(_) => Row::Theme,
            Part::Light => Row::Light,
            Part::Dark => Row::Dark,
            Part::Font => Row::Font,
            Part::Smaller | Part::Larger => Row::Size,
            Part::Bar => Row::Bar,
            Part::Command => Row::Command,
            Part::Folder => Row::Folder,
            Part::Option => Row::Option,
            Part::Sounds => Row::Sounds,
            Part::Awake => Row::Awake,
            Part::Updates => Row::Updates,
            Part::OpenAs => Row::OpenAs,
            Part::Agents | Part::Profiles => Row::Agents,
            Part::Close | Part::File => return None,
        })
    }
}

/// What Option does, as a person would say it.
fn option_label(option: OptionKey) -> &'static str {
    match option {
        OptionKey::AltOnUsLayouts => "Alt on U.S. keyboards",
        OptionKey::Types => "Types characters",
        OptionKey::Alt => "Works as Alt",
        OptionKey::LeftAlt => "Left is Alt, right types",
        OptionKey::RightAlt => "Right is Alt, left types",
    }
}

fn updates_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Download => "Install by themselves",
        Mode::Check => "Ask first",
        Mode::Off => "Never",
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

/// The theme setting for a look, with the themes of each kind chosen.
fn theme_value(look: Look, (light, dark): (Theme, Theme)) -> String {
    match look {
        Look::Auto => format!("{}/{}", light.name, dark.name),
        Look::Light => light.name.to_owned(),
        Look::Dark => dark.name.to_owned(),
    }
}

/// Why a setting was not kept, from a capital.
fn capitalized(why: &str) -> String {
    why.chars().take(1).flat_map(char::to_uppercase).chain(why.chars().skip(1)).collect()
}

/// How a field is left keeping what it says: Return and Tab stay while
/// that cannot be kept; a click elsewhere and closing the card let it go
/// when they come again after that was said. Escape keeps nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leave {
    Stay,
    Go,
}

/// Sizes, in points.
const TOP: f64 = 42.;
const ROW: f64 = 40.;
const LINE: f64 = 16.;
const CONTROL: f64 = 28.;
const FIELD: f64 = 250.;

pub struct SettingsScreen {
    /// The monospaced fonts installed, listed when first wanted.
    fonts: Option<Vec<String>>,
    focus: Option<Part>,
    hover: Option<Part>,
    /// The control pressed, where it was then: a click counts where it was
    /// made though the rows move as it leaves a field.
    held: Option<(Part, Rect)>,
    /// The field typed in, and what it says.
    typing: Option<(Part, TextField)>,
    /// What a field said when it was left to be written, until the window
    /// says whether it was.
    left: Option<(Part, String)>,
    /// Why what was asked last was not kept, by its row; and what the field
    /// said then.
    refused: Option<(Option<Row>, String)>,
    told: Option<String>,
    /// The file's problems, each by the row of the setting its line names.
    problems: Vec<(Option<Row>, String)>,
    read: Vec<Problem>,
    /// How far the rows are scrolled, in points.
    top: f64,
}

struct Laid {
    row: Row,
    label: Rect,
    controls: Vec<(Part, Rect)>,
    /// The text size, between its buttons.
    value: Option<Rect>,
    says: Vec<(String, Rect)>,
    rule: Rect,
}

struct Form {
    card: Rect,
    title: Rect,
    close: Rect,
    /// What scrolls: all under the title.
    view: Rect,
    heads: Vec<(&'static str, Rect)>,
    rows: Vec<Laid>,
    end: Vec<(String, Rect)>,
    file: Rect,
    scrolled: i32,
    most: i32,
}

impl Form {
    fn controls(&self) -> impl Iterator<Item = (Part, Rect)> + '_ {
        let rows = self.rows.iter().flat_map(|laid| laid.controls.iter().copied());
        rows.chain([(Part::File, self.file)]).filter(|(_, r)| r.y >= self.view.y && r.y + r.height <= self.view.y + self.view.height)
    }

    fn rect(&self, part: Part) -> Option<Rect> {
        let rows = self.rows.iter().flat_map(|laid| laid.controls.iter().copied());
        rows.chain([(Part::File, self.file), (Part::Close, self.close)]).find(|(p, _)| *p == part).map(|(_, r)| r)
    }
}

impl SettingsScreen {
    pub fn new() -> Self {
        Self { fonts: None, focus: None, hover: None, held: None, typing: None, left: None, refused: None, told: None, problems: Vec::new(), read: Vec::new(), top: 0. }
    }

    /// The light and dark themes chosen last, `before` these `settings`.
    pub fn remembered(settings: &Settings, (light, dark): (Theme, Theme)) -> (Theme, Theme) {
        match look(settings) {
            Look::Auto => settings.theme,
            Look::Light => (settings.theme.0, dark),
            Look::Dark => (light, settings.theme.1),
        }
    }

    /// Takes what is wrong in the file: each line's setting from the file,
    /// for the row to say it under.
    pub fn problems(&mut self, problems: &[Problem]) {
        if self.read == problems {
            return;
        }
        self.read = problems.to_vec();
        let text = settings::path().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        self.problems = problems
            .iter()
            .map(|(line, problem)| {
                let named = lines.get(line.wrapping_sub(1)).and_then(|text| text.split('#').next()?.split_once('=')).map(|(name, _)| name.trim());
                (named.and_then(Row::named), format!("Line {line}: {problem}"))
            })
            .collect();
    }

    /// Whether a field has the keyboard.
    pub fn typing(&self) -> bool {
        self.typing.is_some()
    }

    /// What Copy copies.
    pub fn selected(&self) -> Option<&str> {
        self.typing.as_ref()?.1.selected_text()
    }

    pub fn select_all(&mut self) {
        if let Some((_, field)) = &mut self.typing {
            field.select_all();
        }
    }

    /// Says why a setting could not be written. A field left for it has
    /// what it said again.
    pub fn refuse(&mut self, name: &str, why: String) {
        if let Some((part, text)) = self.left.take() {
            self.told = Some(text.clone());
            self.typing = Some((part, TextField::new(text, false)));
            self.focus = Some(part);
        }
        self.refused = Some((Row::named(name), capitalized(&why)));
    }

    /// What a menu of the card offers: each choice, whether it holds, and
    /// the setting it writes.
    pub fn menu(&mut self, part: Part, now: &Now) -> Vec<(String, bool, &'static str, String)> {
        let (settings, chosen) = (now.settings, now.chosen);
        match part {
            Part::Light | Part::Dark => {
                let dark = part == Part::Dark;
                let held = if dark { chosen.1 } else { chosen.0 };
                let kinds = theme::every().into_iter().filter(|theme| theme.is_dark() == dark);
                kinds
                    .map(|theme| {
                        let both = if dark { (chosen.0, theme) } else { (theme, chosen.1) };
                        (theme.label().to_owned(), theme.name == held.name, "theme", theme_value(look(settings), both))
                    })
                    .collect()
            }
            Part::Font => self.families().iter().map(|font| (font.clone(), font.eq_ignore_ascii_case(&settings.font), "font", font.clone())).collect(),
            Part::Option => {
                settings::OPTION_KEYS.iter().map(|&(key, name)| (option_label(key).to_owned(), key == settings.option, "option", name.to_owned())).collect()
            }
            Part::Updates => [Mode::Download, Mode::Check, Mode::Off]
                .into_iter()
                .map(|mode| (updates_label(mode).to_owned(), mode == settings.updates, "updates", mode.name().to_owned()))
                .collect(),
            Part::OpenAs => [(true, "Chat", "chat"), (false, "Terminal", "terminal")]
                .into_iter()
                .map(|(chat, title, value)| (title.to_owned(), chat == settings.chat, "agents-open-as", value.to_owned()))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The fonts a Terminal can use: the system's first, then every
    /// monospaced family installed.
    fn families(&mut self) -> &[String] {
        self.fonts.get_or_insert_with(|| {
            let mut fonts = desktop::font::monospaced_families().unwrap_or_default();
            fonts.retain(|font| !font.eq_ignore_ascii_case(settings::SYSTEM_FONT));
            fonts.insert(0, settings::SYSTEM_FONT.to_owned());
            fonts
        })
    }

    /// Whether a control can be used now: a theme of a kind the App does
    /// not show cannot.
    fn usable(part: Part, now: &Now) -> bool {
        match part {
            Part::Light => look(now.settings) != Look::Dark,
            Part::Dark => look(now.settings) != Look::Light,
            _ => true,
        }
    }

    /// What a control shows.
    fn shows(part: Part, now: &Now) -> String {
        let settings = now.settings;
        match part {
            Part::Light => now.chosen.0.label().into(),
            Part::Dark => now.chosen.1.label().into(),
            Part::Font => visible(&settings.font),
            Part::Option => option_label(settings.option).into(),
            Part::Updates => updates_label(settings.updates).into(),
            Part::OpenAs => (if settings.chat { "Chat" } else { "Terminal" }).into(),
            Part::Agents => "Set Up…".into(),
            Part::Profiles => "Profiles…".into(),
            Part::Command => visible(&settings.command),
            Part::Folder => visible(&settings.folder),
            Part::Smaller | Part::Larger => settings.font_size.to_string(),
            Part::Look(_) | Part::Bar | Part::Sounds | Part::Awake | Part::Close | Part::File => String::new(),
        }
    }

    /// The red sentences under a row, or at the end.
    fn says(&self, row: Option<Row>) -> Vec<String> {
        let refused = self.refused.iter().filter(|(of, _)| *of == row).map(|(_, why)| why.clone());
        let mut problems = self.problems.iter().filter(|(of, _)| *of == row).map(|(_, text)| text.clone());
        match row {
            // One for a row: the file tells the rest.
            Some(_) => refused.chain(problems.next()).take(1).collect(),
            None => {
                let mut all: Vec<String> = refused.chain(problems.by_ref().take(3)).collect();
                let more = problems.count();
                if more > 0 {
                    all.push(format!("And {more} more. Open the settings file to see them all."));
                }
                all
            }
        }
    }

    fn form(&self, now: &Now, size: (usize, usize), scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let wide = |style: Style, text: &str| (style.wide(text) * scale).ceil() as i32;
        let width = picker::place(size, scale, px(100.)).width;
        let pad = px(if width < px(400.) { 14. } else { 22. });
        let inner = (width - 2 * pad).max(0);
        let right = pad + inner;
        let wrap = |texts: Vec<String>| -> Vec<String> {
            let room = f64::from(inner) / scale;
            texts.iter().flat_map(|text| multiline::display_lines(text, room).into_iter().map(|range| text[range].trim_end().to_owned()).collect::<Vec<_>>()).collect()
        };
        // From the card's top, before it scrolls.
        let mut y = px(TOP);
        // How much of it the red sentences take.
        let mut said = 0;
        let (mut heads, mut rows) = (Vec::new(), Vec::new());
        for (name, group) in GROUPS {
            y += px(16.);
            heads.push((name, Rect { x: pad, y, width: inner, height: px(16.) }));
            y += px(20.);
            for &row in group {
                let mid = y + px(ROW / 2.);
                let room = (inner - wide(Style::Title, row.label()) - px(12.)).max(px(40.));
                let at = |end: i32, width: i32, height: f64| Rect { x: end - width, y: mid - px(height) / 2, width, height: px(height) };
                let pop = |part: Part| (part, at(right, (wide(Style::Tab, &Self::shows(part, now)) + px(37.)).min(room), CONTROL));
                let (mut controls, mut value) = (Vec::new(), None);
                match row {
                    Row::Theme => {
                        let looks = [(Look::Auto, "Auto"), (Look::Light, "Light"), (Look::Dark, "Dark")];
                        let mut x = right - px(2.) - looks.iter().map(|(_, word)| wide(Style::Tab, word) + px(28.)).sum::<i32>();
                        for (look, word) in looks {
                            let width = wide(Style::Tab, word) + px(28.);
                            controls.push((Part::Look(look), Rect { x, y: mid - px(12.), width, height: px(24.) }));
                            x += width;
                        }
                    }
                    Row::Size => {
                        let larger = at(right, px(CONTROL), CONTROL);
                        let number = at(larger.x - px(2.), px(44.), CONTROL);
                        controls.extend([(Part::Smaller, at(number.x - px(2.), px(CONTROL), CONTROL)), (Part::Larger, larger)]);
                        value = Some(number);
                    }
                    Row::Command => controls.push((Part::Command, at(right, px(FIELD).min(room), CONTROL))),
                    Row::Folder => controls.push((Part::Folder, at(right, px(FIELD).min(room), CONTROL))),
                    Row::Bar => controls.push((Part::Bar, at(right, px(34.), 20.))),
                    Row::Sounds => controls.push((Part::Sounds, at(right, px(34.), 20.))),
                    Row::Awake => controls.push((Part::Awake, at(right, px(34.), 20.))),
                    Row::Agents => {
                        let set_up = at(right, wide(Style::Tab, "Set Up…") + px(24.), CONTROL);
                        controls.extend([(Part::Profiles, at(set_up.x - px(8.), wide(Style::Tab, "Profiles…") + px(24.), CONTROL)), (Part::Agents, set_up)]);
                    }
                    Row::Light => controls.push(pop(Part::Light)),
                    Row::Dark => controls.push(pop(Part::Dark)),
                    Row::Font => controls.push(pop(Part::Font)),
                    Row::Option => controls.push(pop(Part::Option)),
                    Row::Updates => controls.push(pop(Part::Updates)),
                    Row::OpenAs => controls.push(pop(Part::OpenAs)),
                }
                let first = controls.iter().map(|(_, r)| r.x).min().unwrap_or(right);
                let label = Rect { x: pad, y, width: first - pad - px(12.), height: px(ROW) };
                let lines = wrap(self.says(Some(row)));
                let says: Vec<_> = lines.into_iter().enumerate().map(|(i, text)| (text, Rect { x: pad, y: y + px(ROW - 4. + LINE * i as f64), width: inner, height: px(LINE) })).collect();
                let high = px(ROW) + if says.is_empty() { 0 } else { px(LINE) * says.len() as i32 + px(2.) };
                said += high - px(ROW);
                let rule = Rect { x: pad, y: y + high - px(1.), width: inner, height: px(1.) };
                rows.push(Laid { row, label, controls, value, says, rule });
                y += high;
            }
        }
        let end: Vec<_> = wrap(self.says(None)).into_iter().enumerate().map(|(i, text)| (text, Rect { x: pad, y: y + px(8. + LINE * i as f64), width: inner, height: px(LINE) })).collect();
        if !end.is_empty() {
            y += px(8.) + px(LINE) * end.len() as i32;
            said += px(8.) + px(LINE) * end.len() as i32;
        }
        let file = Rect { x: pad, y: y + px(10.), width: wide(Style::Message, "Open the settings file") + px(2.), height: px(18.) };
        let natural = file.y + file.height + px(14.);
        // Where it would be without what is said in red: it reaches down for
        // that, so that the rows stay where they are as it comes and goes.
        let calm = picker::place(size, scale, natural - said);
        let card = Rect { height: natural.min(size.1 as i32 - calm.y - px(8.)).max(calm.height), ..calm };
        let most = (natural - card.height).max(0);
        let scrolled = px(self.top).clamp(0, most);
        let place = |r: Rect| Rect { x: card.x + r.x, y: card.y + r.y - scrolled, ..r };
        for laid in &mut rows {
            laid.label = place(laid.label);
            laid.rule = place(laid.rule);
            laid.value = laid.value.map(place);
            laid.controls.iter_mut().for_each(|(_, r)| *r = place(*r));
            laid.says.iter_mut().for_each(|(_, r)| *r = place(*r));
        }
        let close = Rect { x: card.x + right - px(40.), y: card.y + px(18.), width: px(40.), height: px(24.) };
        Form {
            card,
            title: Rect { x: card.x + pad, y: card.y + px(18.), width: inner - px(48.), height: px(24.) },
            close,
            view: Rect { x: card.x, y: card.y + px(TOP), width: card.width, height: card.height - px(TOP) },
            heads: heads.into_iter().map(|(name, r)| (name, place(r))).collect(),
            rows,
            end: end.into_iter().map(|(text, r)| (text, place(r))).collect(),
            file: place(file),
            scrolled,
            most,
        }
    }

    /// The control at a pixel, of those in sight.
    fn at(form: &Form, now: &Now, x: f64, y: f64) -> Option<Part> {
        if form.close.contains(x, y) {
            return Some(Part::Close);
        }
        form.controls().find(|(part, r)| r.contains(x, y) && Self::usable(*part, now)).map(|(part, _)| part)
    }

    /// The controls Tab goes through, in their order.
    fn stops(now: &Now) -> Vec<Part> {
        let order = [
            Part::Look(look(now.settings)),
            Part::Light,
            Part::Dark,
            Part::Font,
            Part::Smaller,
            Part::Larger,
            Part::Bar,
            Part::Command,
            Part::Folder,
            Part::Option,
            Part::Sounds,
            Part::Awake,
            Part::Updates,
            Part::OpenAs,
            Part::Profiles,
            Part::Agents,
            Part::File,
        ];
        order.into_iter().filter(|part| Self::usable(*part, now)).collect()
    }

    /// The text of a field, inside it.
    fn text_rect(field: Rect, scale: f64) -> Rect {
        let pad = (10. * scale).round() as i32;
        Rect { x: field.x + pad, width: field.width - 2 * pad, ..field }
    }

    /// Scrolls the control with the keyboard into sight.
    fn reveal(&mut self, now: &Now, size: (usize, usize), scale: f64) {
        let form = self.form(now, size, scale);
        let Some(r) = self.focus.and_then(|part| form.rect(part)) else { return };
        let (top, bottom) = (form.view.y + (8. * scale) as i32, form.view.y + form.view.height - (12. * scale) as i32);
        let by = if r.y < top { r.y - top } else if r.y + r.height > bottom { r.y + r.height - bottom } else { 0 };
        self.top = f64::from((form.scrolled + by).clamp(0, form.most)) / scale;
    }

    /// Opens a field to be typed in, all it says selected.
    fn open(&mut self, part: Part, now: &Now) {
        let value = match part {
            Part::Command => &now.settings.command,
            _ => &now.settings.folder,
        };
        self.typing = Some((part, TextField::new(value.clone(), true)));
        self.focus = Some(part);
        self.told = None;
    }

    /// Keeps what the field typed in says: the setting to write, if it is
    /// not what the settings say already. What they would not take is said
    /// under its row and the field stays, but for a second leaving that
    /// lets it go.
    fn keep(&mut self, now: &Now, leave: Leave) -> Result<Option<(&'static str, String)>, ()> {
        let Some((part, field)) = &self.typing else { return Ok(None) };
        let (name, held) = if *part == Part::Command { ("command", &now.settings.command) } else { ("folder", &now.settings.folder) };
        let text = field.value.clone();
        let kept = if text == *held { Ok(held.clone()) } else { settings::typed(name, &text) };
        match kept {
            Err(why) if leave == Leave::Stay || self.told.as_ref() != Some(&text) => {
                self.refused = Some((Row::of(*part), capitalized(&why)));
                self.told = Some(text);
                Err(())
            }
            Err(_) => {
                self.typing = None;
                (self.refused, self.told) = (None, None);
                Ok(None)
            }
            Ok(value) => {
                self.left = Some((*part, text));
                self.typing = None;
                (self.refused, self.told) = (None, None);
                Ok((value != *held).then_some((name, value)))
            }
        }
    }

    /// What closing the card keeps: a field's value to write. While it
    /// cannot be kept, the card stays the first time and says why.
    pub fn closing(&mut self, now: &Now) -> Result<Option<(&'static str, String)>, ()> {
        self.keep(now, Leave::Go)
    }

    /// What a press on a control does.
    fn press(&mut self, part: Part, form: &Form, now: &Now) -> Answer {
        let settings = now.settings;
        let write = |name: &'static str, value: String| Answer { writes: vec![(name, value)], then: Outcome::Stay };
        match part {
            Part::Close => Outcome::Close.into(),
            Part::Look(choice) => write("theme", theme_value(choice, now.chosen)),
            Part::Light | Part::Dark | Part::Font | Part::Option | Part::Updates | Part::OpenAs => match form.rect(part) {
                Some(r) => Outcome::Menu(part, r).into(),
                None => Answer::default(),
            },
            Part::Smaller | Part::Larger => {
                let by = if part == Part::Larger { 1. } else { -1. };
                write("font-size", (settings.font_size + by).clamp(6., 72.).to_string())
            }
            Part::Command | Part::Folder => {
                if self.typing.as_ref().is_none_or(|(open, _)| *open != part) {
                    self.open(part, now);
                }
                Answer::default()
            }
            Part::Bar => write("bar", if settings.bar { "off" } else { "on" }.into()),
            Part::Sounds => write("sounds", if settings.sounds { "off" } else { "on" }.into()),
            Part::Awake => write("awake", if settings.awake { "off" } else { "agents" }.into()),
            Part::Agents => Outcome::Agents.into(),
            Part::Profiles => Outcome::Profiles.into(),
            Part::File => Outcome::File.into(),
        }
    }

    pub fn input(&mut self, view: View, event: &Event, now: &Now, size: (usize, usize), scale: f64) -> Answer {
        self.left = None;
        let form = self.form(now, size, scale);
        let answer = match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(view, key, &form, now),
            Event::Text(text) | Event::Paste(text) => {
                if let Some((_, field)) = &mut self.typing {
                    field.clear_composing();
                    if field.insert(text, matches!(event, Event::Paste(_))) {
                        (self.refused, self.told) = (None, None);
                    }
                }
                Answer::default()
            }
            Event::Marked { text, selected } => {
                if let Some((_, field)) = &mut self.typing {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
                Answer::default()
            }
            Event::Scroll(scroll) if form.card.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                self.top = (self.top - by).clamp(0., f64::from(form.most) / scale);
                self.hover = None;
                Answer::default()
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                Answer::default()
            }
            Event::Mouse(mouse) => self.mouse(mouse, &form, now, scale),
            _ => Answer::default(),
        };
        if matches!(event, Event::Key(_)) {
            self.reveal(now, size, scale);
        }
        answer
    }

    fn mouse(&mut self, mouse: &window::Mouse, form: &Form, now: &Now, scale: f64) -> Answer {
        let part = Self::at(form, now, mouse.x, mouse.y);
        let field = self.typing.as_ref().and_then(|(open, _)| form.rect(*open));
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(Self::pointer_for(part));
                self.hover = part;
            }
            MouseKind::Down if mouse.button == 0 => {
                if !form.card.contains(mouse.x, mouse.y) {
                    return Outcome::Close.into();
                }
                // A new click: what was said of the last change is said no
                // more, unless this one comes to the same.
                if self.typing.is_none() {
                    self.refused = None;
                }
                if let (Some(r), Some((_, text))) = (field, &mut self.typing)
                    && r.contains(mouse.x, mouse.y)
                {
                    let shift = mouse.modifiers & modifiers::SHIFT != 0;
                    text.locate_in(Style::Entry, mouse.x, Self::text_rect(r, scale), scale, shift, mouse.clicks);
                    text.dragging = true;
                    return Answer::default();
                }
                // Elsewhere, a field typed in keeps what it says.
                let Ok(kept) = self.keep(now, Leave::Go) else { return Answer::default() };
                let mut answer = Answer { writes: kept.into_iter().collect(), then: Outcome::Stay };
                // A click shows no ring: that is for the keyboard.
                self.focus = None;
                match part {
                    // A menu opens on the press, as everywhere.
                    Some(menu @ (Part::Light | Part::Dark | Part::Font | Part::Option | Part::Updates | Part::OpenAs)) => {
                        answer.then = self.press(menu, form, now).then;
                    }
                    Some(field @ (Part::Command | Part::Folder)) => self.open(field, now),
                    _ => self.held = part.and_then(|part| Some((part, form.rect(part)?))),
                }
                return answer;
            }
            MouseKind::Dragged => {
                if let (Some(r), Some((_, text))) = (field, &mut self.typing)
                    && text.dragging
                {
                    text.locate_in(Style::Entry, mouse.x, Self::text_rect(r, scale), scale, true, 1);
                }
            }
            MouseKind::Up if mouse.button == 0 => {
                if let Some((_, text)) = &mut self.typing {
                    text.dragging = false;
                }
                if let Some((held, _)) = self.held.take().filter(|(_, at)| at.contains(mouse.x, mouse.y)) {
                    return self.press(held, form, now);
                }
            }
            _ => {}
        }
        Answer::default()
    }

    fn pointer_for(part: Option<Part>) -> Pointer {
        match part {
            Some(Part::Command | Part::Folder) => Pointer::Text,
            Some(_) => Pointer::Link,
            None => Pointer::Arrow,
        }
    }

    /// The pointer over a pixel of the window.
    pub fn pointer(&self, now: &Now, size: (usize, usize), scale: f64, x: f64, y: f64) -> Pointer {
        Self::pointer_for(Self::at(&self.form(now, size, scale), now, x, y))
    }

    fn key(&mut self, view: View, key: &Key, form: &Form, now: &Now) -> Answer {
        self.held = None;
        let back = key.modifiers & modifiers::SHIFT != 0;
        if let Some((part, field)) = &mut self.typing {
            let part = *part;
            if key.composing {
                field.edit_key(view, key);
                return Answer::default();
            }
            let leave = match key.code {
                // Escape goes back a step: the field is left as its
                // setting was, a way out of what was half typed.
                0x35 => {
                    if !key.repeat {
                        self.typing = None;
                        (self.refused, self.told) = (None, None);
                    }
                    return Answer::default();
                }
                0x24 | 0x4c | 0x30 => Leave::Stay,
                _ => {
                    if field.edit_key(view, key) {
                        (self.refused, self.told) = (None, None);
                    }
                    return Answer::default();
                }
            };
            let Ok(kept) = self.keep(now, leave) else { return Answer::default() };
            if key.code == 0x30 {
                self.step(part, back, now);
            }
            return Answer { writes: kept.into_iter().collect(), then: Outcome::Stay };
        }
        if key.repeat && matches!(key.code, 0x35 | 0x24 | 0x4c | 0x31) {
            return Answer::default();
        }
        match (key.code, self.focus) {
            (0x35, _) => Outcome::Close.into(),
            (0x30, _) => {
                let from = self.focus.unwrap_or(if back { Part::Look(Look::Auto) } else { Part::File });
                self.step(from, back, now);
                Answer::default()
            }
            (0x24 | 0x4c | 0x31, Some(part)) => self.press(part, form, now),
            (0x7d, Some(part @ (Part::Light | Part::Dark | Part::Font | Part::Option | Part::Updates | Part::OpenAs))) => self.press(part, form, now),
            (0x7b | 0x7c, Some(Part::Look(held))) => {
                let looks = [Look::Auto, Look::Light, Look::Dark];
                let at = looks.iter().position(|l| *l == held).unwrap_or(0);
                let to = if key.code == 0x7b { at.saturating_sub(1) } else { (at + 1).min(2) };
                self.focus = Some(Part::Look(looks[to]));
                if to == at { Answer::default() } else { self.press(Part::Look(looks[to]), form, now) }
            }
            _ => Answer::default(),
        }
    }

    /// The keyboard to the next control, or the one before: a field is
    /// opened to be typed in.
    fn step(&mut self, from: Part, back: bool, now: &Now) {
        let stops = Self::stops(now);
        let same = |a: Part, b: Part| a == b || matches!((a, b), (Part::Look(_), Part::Look(_)));
        let at = stops.iter().position(|part| same(*part, from));
        let next = match (at, back) {
            (Some(at), false) => stops[(at + 1) % stops.len()],
            (Some(at), true) => stops[(at + stops.len() - 1) % stops.len()],
            (None, false) => stops[0],
            (None, true) => stops[stops.len() - 1],
        };
        self.focus = Some(next);
        if matches!(next, Part::Command | Part::Folder) {
            self.open(next, now);
        }
    }

    /// Draws it over the window, and tells where the caret is.
    pub fn draw(&self, now: &Now, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let c = &theme.chrome;
        let form = self.form(now, size, scale);
        picker::behind(size, theme, marks);
        card::frame(form.card, scale, theme, marks);
        let mut p = Paint { marks, scale };
        p.text(form.title, "Settings", Style::Dialog, Align::Start, c.label);
        let close = if self.hover == Some(Part::Close) { c.secondary } else { c.tertiary };
        p.text(form.close, "Esc", Style::Message, Align::End, close);
        if form.scrolled > 0 {
            p.fill(Rect { y: form.view.y - p.px(1.), height: p.px(1.), ..form.view }, 0., c.rule);
        }
        p.marks.push(Mark::Clip(Some(form.view)));
        for (name, r) in &form.heads {
            p.text(*r, name, Style::Section, Align::Start, c.secondary);
        }
        let mut caret = None;
        let red = theme.status_label("error");
        for laid in &form.rows {
            let usable = laid.controls.iter().all(|(part, _)| Self::usable(*part, now));
            p.text(laid.label, laid.row.label(), Style::Title, Align::Start, if usable { c.label } else { c.tertiary });
            p.fill(laid.rule, 0., c.rule);
            for (text, r) in &laid.says {
                p.text(*r, text, Style::Entry, Align::Start, red);
            }
            if laid.row == Row::Theme {
                let (first, last) = (laid.controls[0].1, laid.controls[laid.controls.len() - 1].1);
                let track = Rect { x: first.x - p.px(2.), y: first.y - p.px(2.), width: last.x + last.width - first.x + p.px(4.), height: first.height + p.px(4.) };
                if matches!(self.focus, Some(Part::Look(_))) {
                    ring(&mut p, track, 9., theme);
                }
                p.fill(track, 9., tint(c.label, 0x14));
            }
            for &(part, r) in &laid.controls {
                if self.focus == Some(part) && !matches!(part, Part::Look(_)) {
                    ring(&mut p, r, if matches!(part, Part::Sounds | Part::Bar | Part::Awake) { 10. } else { 8. }, theme);
                }
                if let Some(at) = self.control(part, r, now, theme, &mut p) {
                    caret = Some(at);
                    p.marks.push(Mark::Clip(Some(form.view)));
                }
            }
            if let Some(r) = laid.value {
                p.text(r, &Self::shows(Part::Smaller, now), Style::Tab, Align::Center, c.label);
            }
        }
        for (text, r) in &form.end {
            p.text(*r, text, Style::Entry, Align::Start, red);
        }
        if self.focus == Some(Part::File) {
            ring(&mut p, form.file, 4., theme);
            p.fill(form.file, 4., tint(c.card, 0xff));
        }
        let over = self.hover == Some(Part::File);
        p.text(form.file, "Open the settings file", Style::Message, Align::Start, if over { c.label } else { c.secondary });
        p.marks.push(Mark::Clip(None));
        if form.most > 0 {
            let track = form.view;
            let height = (track.height * track.height / (track.height + form.most)).max(p.px(24.));
            let y = track.y + (track.height - height) * form.scrolled / form.most;
            p.fill(Rect { x: form.card.x + form.card.width - p.px(6.), y, width: p.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
        }
        caret
    }

    /// Draws a control; a field typed in tells where its caret is.
    fn control(&self, part: Part, r: Rect, now: &Now, theme: &Theme, p: &mut Paint<'_, '_>) -> Option<Rect> {
        let c = &theme.chrome;
        let usable = Self::usable(part, now);
        let face = tint(c.label, if !usable { 0x08 } else if self.hover == Some(part) || self.held.is_some_and(|(held, _)| held == part) { 0x20 } else { 0x12 });
        match part {
            Part::Look(choice) => {
                let on = look(now.settings) == choice;
                if on {
                    let face = if theme.is_dark() {
                        let mix = |i: usize| ((u16::from(c.card[i]) * 84 + u16::from(c.label[i]) * 16) / 100) as u8;
                        [mix(0), mix(1), mix(2), 0xff]
                    } else {
                        let soft = p.px(3.) as u16;
                        p.marks.push(Mark::Shadow { x: r.x, y: r.y + p.px(1.), width: r.width as u16, height: r.height as u16, radius: p.px(7.) as u16, soft, color: [0, 0, 0, 0x22] });
                        [0xff; 4]
                    };
                    p.fill(r, 7., face);
                } else if self.hover == Some(part) {
                    p.fill(r, 7., tint(c.label, 0x0c));
                }
                let word = match choice {
                    Look::Auto => "Auto",
                    Look::Light => "Light",
                    Look::Dark => "Dark",
                };
                p.text(r, word, Style::Tab, Align::Center, if on { c.label } else { c.secondary });
            }
            Part::Command | Part::Folder => {
                p.fill(r, 8., face);
                let text = Self::text_rect(r, p.scale);
                let empty = if part == Part::Command { "Login shell" } else { "~" };
                if let Some((_, field)) = self.typing.as_ref().filter(|(open, _)| *open == part) {
                    return field.paint_in(Style::Entry, p, theme, text, true, empty);
                }
                let value = Self::shows(part, now);
                let (shown, ink) = if value.is_empty() { (empty.to_owned(), c.tertiary) } else { (value, c.label) };
                p.text(text, &shown, Style::Entry, Align::Start, ink);
            }
            Part::Sounds | Part::Bar | Part::Awake => {
                let on = match part {
                    Part::Bar => now.settings.bar,
                    Part::Awake => now.settings.awake,
                    _ => now.settings.sounds,
                };
                p.fill(r, 10., if on { tint(theme.accent(), 0xff) } else { tint(c.label, 0x26) });
                let side = p.px(16.);
                let x = if on { r.x + r.width - p.px(2.) - side } else { r.x + p.px(2.) };
                p.fill(Rect { x, y: r.y + p.px(2.), width: side, height: side }, 8., [0xff; 4]);
            }
            Part::Smaller | Part::Larger => {
                p.fill(r, 8., face);
                p.text(r, if part == Part::Smaller { "−" } else { "+" }, Style::Tab, Align::Center, c.secondary);
            }
            Part::Agents | Part::Profiles => {
                p.fill(r, 8., face);
                p.text(r, if part == Part::Agents { "Set Up…" } else { "Profiles…" }, Style::Tab, Align::Center, c.label);
            }
            Part::Light | Part::Dark | Part::Font | Part::Option | Part::Updates | Part::OpenAs => {
                p.fill(r, 8., face);
                let ink = if usable { c.label } else { c.tertiary };
                let text = Rect { x: r.x + p.px(11.), width: r.width - p.px(37.) + 1, ..r };
                p.text(text, &Self::shows(part, now), Style::Tab, Align::Start, ink);
                p.sized(Rect { x: r.x + r.width - p.px(20.), width: p.px(12.), ..r }, Icon::Down, 12., c.tertiary);
            }
            Part::Close | Part::File => {}
        }
        None
    }

    /// Where everything is, as the window's tests read it.
    pub fn describe(&self, now: &Now, size: (usize, usize), scale: f64) -> String {
        let form = self.form(now, size, scale);
        let mut out = format!("setting card {}{}\n", form.card, if form.most > 0 { " scrolls" } else { "" });
        let _ = writeln!(out, "setting close {}", form.close);
        for (part, r) in form.controls() {
            let name = match part {
                Part::Look(Look::Auto) => "theme-auto",
                Part::Look(Look::Light) => "theme-light",
                Part::Look(Look::Dark) => "theme-dark",
                Part::Light => "light",
                Part::Dark => "dark",
                Part::Font => "font",
                Part::Smaller => "smaller",
                Part::Larger => "larger",
                Part::Command => "command",
                Part::Folder => "folder",
                Part::Option => "option",
                Part::Bar => "bar",
                Part::Sounds => "sounds",
                Part::Awake => "awake",
                Part::Updates => "updates",
                Part::OpenAs => "agents-open-as",
                Part::Agents => "agents",
                Part::Profiles => "agent-profiles",
                Part::File => "open-file",
                Part::Close => "close",
            };
            let shown = match part {
                Part::Look(choice) if look(now.settings) == choice => "on".into(),
                Part::Sounds => (if now.settings.sounds { "on" } else { "off" }).into(),
                Part::Bar => (if now.settings.bar { "on" } else { "off" }).into(),
                Part::Awake => (if now.settings.awake { "on" } else { "off" }).into(),
                // The text size is said once, beside the larger.
                Part::Smaller => String::new(),
                _ if !Self::usable(part, now) => format!("off {}", Self::shows(part, now)),
                _ => Self::shows(part, now),
            };
            let focus = if self.focus == Some(part) { " focus" } else { "" };
            let _ = writeln!(out, "setting {name} {r}{focus} {shown}");
        }
        let says = form.rows.iter().flat_map(|laid| laid.says.iter().map(move |(text, r)| (laid.row.label(), text, r)));
        for (row, text, r) in says.chain(form.end.iter().map(|(text, r)| ("end", text, r))) {
            let _ = writeln!(out, "setting-says {} {r} {text}", row.to_lowercase().replace(' ', "-"));
        }
        if let Some((part, field)) = &self.typing
            && let Some(r) = form.rect(*part)
        {
            let state = match field.describe() {
                _ if field.all_selected() && !field.value.is_empty() => "selected".to_owned(),
                said if said.is_empty() => "caret".to_owned(),
                said => said.trim_start().to_owned(),
            };
            let _ = writeln!(out, "field {} {r} {state} {}", if *part == Part::Command { "command" } else { "folder" }, field.value);
        }
        out
    }
}

/// The keyboard's ring around a control: a larger shape behind it, the
/// card's face inside, and the control over that.
fn ring(p: &mut Paint<'_, '_>, r: Rect, radius: f64, theme: &Theme) {
    let edge = p.px(2.);
    p.fill(Rect { x: r.x - edge, y: r.y - edge, width: r.width + 2 * edge, height: r.height + 2 * edge }, radius + 2., tint(theme.accent(), 0xc0));
    p.fill(r, radius, tint(theme.chrome.card, 0xff));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::{DARK, LIGHT, OLED};

    fn now(settings: &Settings) -> Now<'_> {
        Now { settings, chosen: SettingsScreen::remembered(settings, (LIGHT, OLED)) }
    }

    #[test]
    fn the_card_stands_where_the_drawing_has_it() {
        let settings = Settings { theme: (LIGHT, OLED), ..Settings::default() };
        let (card, now) = (SettingsScreen::new(), now(&settings));
        let form = card.form(&now, (1280, 800), 1.);
        // `rest.html`: 620 wide, 18 and 14 points at its ends, three groups
        // of 40-point rows, and the row of how agents open; nothing to
        // scroll in a window 800 high.
        assert_eq!(form.card, Rect { x: 330, y: 16, width: 620, height: 752 });
        assert_eq!(form.most, 0);
        assert_eq!((form.title.x, form.title.y), (352, 16 + 18));
        let first = &form.rows[0];
        assert_eq!((first.label.x, first.label.y, first.label.height), (352, 16 + 78, 40));
        let runs = form.rect(Part::Command).unwrap();
        assert_eq!(runs, Rect { x: 928 - 250, y: 16 + 354 + 6, width: 250, height: 28 });
        assert_eq!(form.rect(Part::Larger).unwrap().x + 28, 928);
        assert_eq!(form.rect(Part::Sounds).unwrap(), Rect { x: 928 - 34, y: 16 + 510 + 10, width: 34, height: 20 });
        // Agents keep the computer awake, a switch after Sounds.
        assert_eq!(form.rect(Part::Awake).unwrap(), Rect { x: 928 - 34, y: 16 + 550 + 10, width: 34, height: 20 });
        // The bar at the bottom is a look of the window, last of them.
        assert_eq!(form.rect(Part::Bar).unwrap(), Rect { x: 928 - 34, y: 16 + 278 + 10, width: 34, height: 20 });
        assert_eq!(form.file.y, 16 + 680 + 40);
        assert!(form.heads.iter().map(|(name, _)| *name).eq(["Look", "Terminal", "Moonship"]));
        assert_eq!(form.heads[1].1.y, 16 + 334);
    }

    #[test]
    fn in_a_small_window_the_rows_scroll_and_the_one_with_the_keyboard_stays_in_sight() {
        let settings = Settings::default();
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        for scale in [1., 2.] {
            let size = ((320. * scale) as usize, (240. * scale) as usize);
            let form = card.form(&now, size, scale);
            assert!(form.card.x >= 0 && form.card.y >= 0 && form.card.x + form.card.width <= size.0 as i32 && form.card.y + form.card.height <= size.1 as i32);
            assert!(form.most > 0);
            // Every control fits in its row beside its label.
            for laid in &form.rows {
                for (_, r) in &laid.controls {
                    assert!(r.x >= laid.label.x + laid.label.width && r.x + r.width <= form.card.x + form.card.width, "{:?}", laid.row);
                }
            }
            for _ in 0..12 {
                card.step(card.focus.unwrap_or(Part::File), false, &now);
                card.reveal(&now, size, scale);
                let form = card.form(&now, size, scale);
                let r = form.rect(card.focus.unwrap()).unwrap();
                assert!(r.y >= form.view.y && r.y + r.height <= form.view.y + form.view.height, "{:?}", card.focus);
            }
            card.typing = None;
        }
    }

    #[test]
    fn a_field_keeps_what_was_typed_and_says_in_its_row_what_cannot_be() {
        let settings = Settings { command: "fish".into(), ..Settings::default() };
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        card.open(Part::Command, &now);
        assert_eq!(card.selected(), Some("fish"));
        // Nothing new: nothing to write, and the field is left.
        assert_eq!(card.keep(&now, Leave::Stay), Ok(None));
        assert!(!card.typing());
        card.open(Part::Command, &now);
        card.typing.as_mut().unwrap().1 = TextField::new("  /bin/sh -l ".into(), false);
        assert_eq!(card.keep(&now, Leave::Stay), Ok(Some(("command", "/bin/sh -l".into()))));
        // The file could not be written: the field again, as it was.
        card.refuse("command", "cannot write the settings: no room".into());
        assert_eq!(card.typing.as_ref().map(|(part, f)| (*part, f.value.as_str())), Some((Part::Command, "  /bin/sh -l ")));
        assert_eq!(card.says(Some(Row::Command)), ["Cannot write the settings: no room"]);
        // What the settings do not take stays, said under its row, however
        // often Return is pressed.
        card.typing.as_mut().unwrap().1 = TextField::new("/nowhere/at/all".into(), false);
        for _ in 0..2 {
            assert_eq!(card.keep(&now, Leave::Stay), Err(()));
        }
        assert_eq!(card.says(Some(Row::Command)), ["/nowhere/at/all is not executable on this computer"]);
        assert!(card.typing());
        // Escape or closing lets it go once that was said.
        assert_eq!(card.closing(&now), Ok(None));
        assert!(!card.typing() && card.says(Some(Row::Command)).is_empty());
        // Said first, when Escape is the first to leave it.
        card.open(Part::Folder, &now);
        card.typing.as_mut().unwrap().1 = TextField::new("/nowhere".into(), false);
        assert_eq!(card.keep(&now, Leave::Go), Err(()));
        assert_eq!(card.says(Some(Row::Folder)), ["There is no folder at /nowhere"]);
        assert_eq!(card.keep(&now, Leave::Go), Ok(None));
    }

    #[test]
    fn tab_goes_through_every_control_that_can_be_used_and_opens_the_fields() {
        let settings = Settings { theme: (DARK, DARK), ..Settings::default() };
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        let mut seen = Vec::new();
        for _ in 0..17 {
            card.step(card.focus.unwrap_or(Part::File), false, &now);
            seen.push(card.focus.unwrap());
            if card.typing() {
                assert_eq!(card.keep(&now, Leave::Stay), Ok(None));
            }
        }
        // Always dark: no light theme to choose.
        assert_eq!(seen[..6], [Part::Look(Look::Dark), Part::Dark, Part::Font, Part::Smaller, Part::Larger, Part::Bar]);
        assert_eq!(seen[9..11], [Part::Sounds, Part::Awake]);
        assert_eq!(seen[12..16], [Part::OpenAs, Part::Profiles, Part::Agents, Part::File]);
        assert_eq!(seen[16], Part::Look(Look::Dark));
        assert!(!seen.contains(&Part::Light));
        card.step(Part::Folder, true, &now);
        assert_eq!((card.focus, card.typing.as_ref().map(|(part, _)| *part)), (Some(Part::Command), Some(Part::Command)));
    }

    #[test]
    fn each_menu_ticks_what_holds_and_writes_as_the_file_says_it() {
        let settings = Settings { theme: (LIGHT, OLED), updates: Mode::Check, option: OptionKey::LeftAlt, ..Settings::default() };
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        let dark = card.menu(Part::Dark, &now);
        assert!(dark.iter().any(|item| *item == ("OLED".into(), true, "theme", "light/oled".into())), "{dark:?}");
        assert!(dark.iter().any(|item| *item == ("Dark".into(), false, "theme", "light/dark".into())), "{dark:?}");
        let updates: Vec<_> = card.menu(Part::Updates, &now).into_iter().map(|(title, holds, _, value)| (title, holds, value)).collect();
        assert_eq!(updates, [("Install by themselves".into(), false, "download".into()), ("Ask first".into(), true, "check".into()), ("Never".into(), false, "off".into())]);
        let option = card.menu(Part::Option, &now);
        assert_eq!(option.iter().filter(|item| item.1).map(|item| item.3.as_str()).collect::<Vec<_>>(), ["left-alt"]);
        let font = card.menu(Part::Font, &now);
        assert_eq!((font[0].0.as_str(), font[0].1), (settings::SYSTEM_FONT, true));
    }

    #[test]
    fn the_files_problems_are_said_under_their_rows_and_the_rest_at_the_end() {
        let mut card = SettingsScreen::new();
        card.problems = vec![
            (Some(Row::Size), "Line 2: font-size is a size in points from 6 to 72, not \"99\"".into()),
            (Some(Row::Size), "Line 5: font-size is a size in points from 6 to 72, not \"0\"".into()),
            (None, "Line 3: no setting called \"colour\"".into()),
        ];
        assert_eq!(card.says(Some(Row::Size)).len(), 1);
        assert_eq!(card.says(None), ["Line 3: no setting called \"colour\""]);
        let settings = Settings::default();
        let form = card.form(&now(&settings), (1280, 800), 1.);
        let size = form.rows.iter().find(|laid| laid.row == Row::Size).unwrap();
        assert_eq!(size.says.len(), 1);
        assert!(size.rule.y > size.says[0].1.y && form.end.len() == 1 && form.end[0].1.y > size.rule.y);
        // Too high for the window: it scrolls.
        assert_eq!((form.card.height, form.most), (800 - 16 - 8, 752 + (16 + 2) + (8 + 16) - (800 - 16 - 8)));
    }
}
