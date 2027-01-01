//! The App's themes: light, dark and OLED (pure black): Apple's system
//! colors for text and Statuses, around Terminals shown on cards.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use vt::{Color, ColorKind};

use crate::palette::Palette;

/// An opaque color: red, green, blue.
pub type Rgb = [u8; 3];

/// A color and how opaque it is: red, green, blue, alpha.
pub type Rgba = [u8; 4];

/// The App's own colors, around its Terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chrome {
    /// The window under everything: the Sidebar lies on it, and the cards
    /// the Main area shows its Terminals in.
    pub window: Rgb,
    /// A name, what an Agent says under it, and what only helps to tell
    /// two names apart.
    pub label: Rgb,
    pub secondary: Rgb,
    pub tertiary: Rgb,
    /// The workspace in front and its shadow, a row under the pointer, and
    /// the tab in front, which lies on a card.
    pub focus: Rgba,
    pub focus_shadow: Rgba,
    pub hover: Rgba,
    pub tab: Rgba,
    /// A control's face on a card, and a field's.
    pub tile: Rgba,
    pub group: Rgba,
    /// Lines that part things, and the edge of a Terminal's card.
    pub rule: Rgba,
    pub edge: Rgba,
    /// How much the Panes keys do not go to are dimmed.
    pub dim: u8,
    /// The Statuses' colors: idle, working, blocked, done, error.
    pub status: [Rgb; 5],
    /// A row taken up by the pointer, and the shadow it casts.
    pub lifted: Rgb,
    pub shadow: Rgba,
    /// A card on the Sidebar, as the Attention strip's, and the cards shown
    /// over the window: opaque.
    pub card: Rgb,
    /// The chosen segment of a segmented control on a dark theme, and the
    /// ground of a chip while its card is open.
    pub chosen: Rgb,
}

impl Chrome {
    /// The chosen row of a list on a card, where the light theme's white
    /// would not show.
    pub fn focus_on_card(&self) -> Rgba {
        self.tab
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub name: &'static str,
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Rgb,
    /// Behind selected text.
    pub selection: Rgb,
    /// The first sixteen indexed colors: black, red, green, yellow, blue,
    /// magenta, cyan, white, then their bright forms.
    pub palette: [Rgb; 16],
    pub chrome: Chrome,
}

pub const LIGHT: Theme = Theme {
    name: "light",
    background: [0xff, 0xff, 0xff],
    foreground: [0x1d, 0x1d, 0x1f],
    cursor: [0x00, 0x7a, 0xff],
    selection: [0xb4, 0xd7, 0xff],
    palette: [
        [0x1d, 0x1d, 0x1f],
        [0xd7, 0x00, 0x15],
        [0x24, 0x8a, 0x3d],
        [0xb2, 0x50, 0x00],
        [0x00, 0x40, 0xdd],
        [0x89, 0x44, 0xab],
        [0x00, 0x71, 0xa4],
        [0xc7, 0xc7, 0xcc],
        [0x6e, 0x6e, 0x73],
        [0xff, 0x3b, 0x30],
        [0x34, 0xc7, 0x59],
        [0xff, 0x95, 0x00],
        [0x00, 0x7a, 0xff],
        [0xaf, 0x52, 0xde],
        [0x32, 0xad, 0xe6],
        [0xf2, 0xf2, 0xf7],
    ],
    chrome: Chrome {
        window: [0xf3, 0xf4, 0xf7],
        label: [0x1d, 0x1d, 0x1f],
        secondary: [0x64, 0x68, 0x76],
        tertiary: [0x71, 0x75, 0x83],
        focus: [0xff, 0xff, 0xff, 0xff],
        focus_shadow: [15, 26, 55, 0x18],
        hover: [15, 26, 55, 0x0c],
        tab: [20, 40, 90, 0x13],
        tile: [0, 0, 0, 0x0e],
        group: [32, 48, 82, 0x0b],
        rule: [0, 0, 0, 0x0f],
        edge: [0, 0, 0, 0x1a],
        dim: 0x52,
        status: [[0x8e, 0x8e, 0x93], [0x2f, 0x62, 0xf0], [0xe0, 0x7b, 0x00], [0x1f, 0x9d, 0x44], [0xe0, 0x34, 0x2b]],
        lifted: [0xff, 0xff, 0xff],
        shadow: [0, 0, 0, 0x2e],
        card: [0xff, 0xff, 0xff],
        chosen: [0xde, 0xe5, 0xf4],
    },
};

pub const DARK: Theme = Theme {
    name: "dark",
    background: [0x0f, 0x0f, 0x11],
    foreground: [0xf2, 0xf2, 0xf5],
    cursor: [0x0a, 0x84, 0xff],
    selection: [0x3f, 0x63, 0x8b],
    palette: DARK_PALETTE,
    chrome: Chrome {
        window: [0x16, 0x16, 0x18],
        label: [0xf2, 0xf2, 0xf5],
        secondary: [0x9d, 0x9d, 0xa6],
        tertiary: [0x7f, 0x7f, 0x89],
        focus: [0xff, 0xff, 0xff, 0x19],
        focus_shadow: [0, 0, 0, 0],
        hover: [0xff, 0xff, 0xff, 0x0c],
        tab: [0xff, 0xff, 0xff, 0x19],
        tile: [0xff, 0xff, 0xff, 0x14],
        group: [0xff, 0xff, 0xff, 0x0a],
        rule: [0xff, 0xff, 0xff, 0x14],
        edge: [0xff, 0xff, 0xff, 0x17],
        dim: 0x52,
        status: [[0x8e, 0x8e, 0x93], [0x6b, 0x91, 0xff], [0xff, 0x9f, 0x0a], [0x30, 0xd1, 0x58], [0xff, 0x45, 0x3a]],
        lifted: [0x34, 0x34, 0x37],
        shadow: [0, 0, 0, 0x80],
        card: [0x1d, 0x1d, 0x1f],
        chosen: [0x38, 0x38, 0x3c],
    },
};

/// Dark in the blue-grey of Moonship before 0.29, kept as a look of its
/// own for whoever likes it; themes made from a palette take their window
/// from it, as they did.
pub const SLATE: Theme = Theme {
    name: "slate",
    background: [0x18, 0x19, 0x1c],
    foreground: [0xf2, 0xf2, 0xf5],
    cursor: [0x0a, 0x84, 0xff],
    selection: [0x3f, 0x63, 0x8b],
    palette: DARK_PALETTE,
    chrome: Chrome {
        window: [0x1f, 0x20, 0x24],
        label: [0xf2, 0xf2, 0xf5],
        secondary: [0xa4, 0xa7, 0xb3],
        tertiary: [0x89, 0x8c, 0x98],
        focus: [0xff, 0xff, 0xff, 0x19],
        focus_shadow: [0, 0, 0, 0],
        hover: [0xff, 0xff, 0xff, 0x0c],
        tab: [0xff, 0xff, 0xff, 0x19],
        tile: [0xff, 0xff, 0xff, 0x14],
        group: [0xff, 0xff, 0xff, 0x0a],
        rule: [0xff, 0xff, 0xff, 0x14],
        edge: [0xff, 0xff, 0xff, 0x14],
        dim: 0x52,
        status: [[0x8e, 0x8e, 0x93], [0x6b, 0x91, 0xff], [0xff, 0x9f, 0x0a], [0x30, 0xd1, 0x58], [0xff, 0x45, 0x3a]],
        lifted: [0x3d, 0x3d, 0x41],
        shadow: [0, 0, 0, 0x80],
        card: [0x2a, 0x2b, 0x31],
        chosen: [0x46, 0x48, 0x51],
    },
};

/// Dark, on true black, which an OLED display leaves unlit: the Sidebar too.
pub const OLED: Theme = Theme {
    name: "oled",
    background: [0, 0, 0],
    foreground: [0xe8, 0xe8, 0xed],
    chrome: Chrome {
        window: [0, 0, 0],
        label: [0xe8, 0xe8, 0xed],
        secondary: [0x8e, 0x8e, 0x93],
        tertiary: [0x78, 0x78, 0x7f],
        focus: [0xff, 0xff, 0xff, 0x1c],
        hover: [0xff, 0xff, 0xff, 0x13],
        tab: [0xff, 0xff, 0xff, 0x1c],
        tile: [0xff, 0xff, 0xff, 0x1c],
        group: [0xff, 0xff, 0xff, 0x0d],
        rule: [0xff, 0xff, 0xff, 0x16],
        edge: [0xff, 0xff, 0xff, 0x24],
        status: [[0x8e, 0x8e, 0x93], [0x4f, 0x7d, 0xff], [0xff, 0x9f, 0x0a], [0x30, 0xd1, 0x58], [0xff, 0x45, 0x3a]],
        lifted: [0x24, 0x24, 0x26],
        card: [0x13, 0x13, 0x15],
        chosen: [0x3a, 0x3a, 0x3c],
        ..DARK.chrome
    },
    ..DARK
};

const DARK_PALETTE: [Rgb; 16] = [
    [0x2c, 0x2c, 0x2e],
    [0xff, 0x45, 0x3a],
    [0x30, 0xd1, 0x58],
    [0xff, 0xd6, 0x0a],
    [0x0a, 0x84, 0xff],
    [0xbf, 0x5a, 0xf2],
    [0x64, 0xd2, 0xff],
    [0xd1, 0xd1, 0xd6],
    [0x63, 0x63, 0x66],
    [0xff, 0x6b, 0x61],
    [0x5d, 0xe0, 0x7d],
    [0xff, 0xe0, 0x5c],
    [0x40, 0x9c, 0xff],
    [0xda, 0x8f, 0xff],
    [0x8a, 0xe0, 0xff],
    [0xff, 0xff, 0xff],
];

pub const THEMES: [Theme; 4] = [LIGHT, DARK, SLATE, OLED];

/// The yellow of what is found in a Terminal.
const FOUND: Rgb = [0xff, 0xd6, 0x0a];

/// The one scale everything that floats and every control is measured by:
/// type, radii and heights, in points.
pub mod scale {
    use super::super::glyphs::Style;

    /// Type: a dim second line and a key.
    pub const DIM: Style = Style::Message;

    /// Radii: a menu, a group or a card, a dialog, a control, and the
    /// highlight of a row inside a menu.
    pub const MENU: f64 = 10.;
    pub const GROUP: f64 = 12.;
    pub const DIALOG: f64 = 14.;
    pub const CONTROL: f64 = 7.;
    pub const HIGHLIGHT: f64 = 6.;

    /// Heights: a control in a row, a menu's row, and the padding a menu
    /// keeps around its rows.
    pub const CONTROL_HIGH: f64 = 28.;
    /// A switch, its knob, and a check box: as the drawing has them.
    pub const SWITCH: (f64, f64) = (32., 19.);
    pub const KNOB: f64 = 15.;
    pub const CHECK: f64 = 16.;
    /// A segment inside its control, and a key's cap.
    pub const SEGMENT_HIGH: f64 = 22.;
    pub const CAP_HIGH: f64 = 18.;
    pub const MENU_ROW: f64 = 28.;
    pub const MENU_PAD: f64 = 4.;
}

/// How many colors projects are told apart by.
pub const HUES: usize = 8;

/// Whether `name` is one of the built-in themes.
pub fn is_builtin(name: &str) -> bool {
    THEMES.iter().any(|theme| theme.name == name)
}

/// Whether `name` is allowed as an imported theme's name: 1 to 64 bytes of
/// UTF-8, no `/`, which parts a light theme from a dark one in the
/// settings, and no `#`, which begins a comment there; no control
/// character, not starting with `.`, not starting or ending with
/// whitespace, and no built-in theme's name in any case, which the
/// settings screen would show twice.
pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.contains(['/', '#'])
        && !name.starts_with('.')
        && name.trim() == name
        && !name.chars().any(char::is_control)
        && !THEMES.iter().any(|theme| theme.name.eq_ignore_ascii_case(name))
}

/// Where imported themes live: a `themes` folder beside the settings file.
pub fn folder() -> Option<PathBuf> {
    folder_for(&crate::settings::path()?)
}

/// The `themes` folder beside a settings file at `settings_path`.
pub fn folder_for(settings_path: &Path) -> Option<PathBuf> {
    Some(settings_path.parent()?.join("themes"))
}

/// Leaks each distinct imported theme name once for the life of the process so
/// `Theme` keeps `Copy` and `&'static str` without growing on settings reloads.
fn intern(name: &str) -> &'static str {
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut set = NAMES.get_or_init(|| Mutex::new(HashSet::new())).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&existing) = set.get(name) {
        return existing;
    }
    let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
    set.insert(leaked);
    leaked
}

/// Preserve the exact chrome for a built-in palette, including a theme
/// that inherits both terminal colors. Custom palettes retain their own
/// tint and contrast, independent of changes to the built-in window colors.
pub fn chrome_for(background: Rgb, foreground: Rgb) -> Chrome {
    if let Some(theme) = THEMES.into_iter().find(|t| t.background == background && t.foreground == foreground) {
        return theme.chrome;
    }
    // The color `t` of the way from the background to the text.
    let toward = |t: f64| -> Rgb { std::array::from_fn(|i| (f64::from(background[i]) + t * (f64::from(foreground[i]) - f64::from(background[i]))).round() as u8) };
    if !is_dark_background(background) {
        // The window a little darker than the Terminals, and what lies on
        // it as light as they are.
        let [r, g, b] = background;
        Chrome { window: toward(0.048), label: foreground, secondary: toward(0.66), tertiary: toward(0.48), focus: [r, g, b, 0xff], lifted: background, card: background, chosen: toward(0.11), ..LIGHT.chrome }
    } else if background == [0, 0, 0] {
        // True black, which an OLED display leaves unlit: the window too.
        Chrome { window: background, label: foreground, secondary: toward(0.615), tertiary: toward(0.46), lifted: toward(0.157), card: toward(0.096), chosen: toward(0.253), ..OLED.chrome }
    } else {
        // The window a little lighter than the Terminals, and what lies on
        // it lighter still.
        Chrome { window: toward(0.033), label: foreground, secondary: toward(0.65), tertiary: toward(0.46), lifted: toward(0.17), card: toward(0.087), chosen: toward(0.22), ..SLATE.chrome }
    }
}

/// How light a color is to the eye, from 0 to 1, as WCAG counts it.
pub fn luminance(rgb: Rgb) -> f64 {
    let [r, g, b] = rgb.map(|n| {
        let x = f64::from(n) / 255.;
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// How well one color stands out from another, from 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The color `t` of the way from one to another.
pub fn between(from: Rgb, to: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|i| (f64::from(from[i]) + t * (f64::from(to[i]) - f64::from(from[i]))).round() as u8)
}

/// `ink`, or as little of the way from it to `strong` as it takes to be
/// read on `ground`: a contrast of `least`, where `strong` has it.
pub fn readable(ink: Rgb, ground: Rgb, strong: Rgb, least: f64) -> Rgb {
    (0..=20).map(|step| between(ink, strong, f64::from(step) / 20.)).find(|ink| contrast(*ink, ground) >= least).unwrap_or(strong)
}

/// Whether a background color is darker than gray.
fn is_dark_background(background: Rgb) -> bool {
    background.iter().map(|&c| u32::from(c)).sum::<u32>() < 3 * 128
}

/// Finds a regular file in `dir` whose file name matches `name` exactly, even
/// on a case-insensitive filesystem.
fn exact_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let wanted = OsStr::new(name);
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        if entry.file_name() == wanted {
            let path = entry.path();
            return path.is_file().then_some(path);
        }
    }
    None
}

/// Reads an imported Ghostty theme file; any problem yields `None`.
fn read_imported(path: &Path, name: &str) -> Option<Theme> {
    let text = std::fs::read_to_string(path).ok()?;
    let palette = Palette::from_ghostty(&text).ok()?;
    Some(Theme::from_palette(name, &palette))
}

/// Every valid-named, non-built-in regular file in `dir`, sorted by name.
pub(crate) fn imported_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if !is_valid_name(&name) || is_builtin(&name) {
                return None;
            }
            let path = entry.path();
            path.is_file().then_some((name, path))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// Every usable theme's name: the built-ins in their order, then the valid
/// imported ones in `dir`, sorted.
pub(crate) fn available_names_in(dir: Option<&Path>) -> Vec<String> {
    every_in(dir).iter().map(|theme| theme.name.to_owned()).collect()
}

/// Every usable theme: the built-ins in their order, then the imported
/// ones in `dir` that can be read, by name.
fn every_in(dir: Option<&Path>) -> Vec<Theme> {
    let imported = dir.map(imported_files).unwrap_or_default();
    THEMES.into_iter().chain(imported.iter().filter_map(|(name, path)| read_imported(path, name))).collect()
}

/// Every usable theme, as `every_in` the themes folder lists them.
pub fn every() -> Vec<Theme> {
    every_in(folder().as_deref())
}

/// Every usable theme's name: the built-ins in their order, then the valid
/// imported ones, sorted.
pub fn available_names() -> Vec<String> {
    available_names_in(folder().as_deref())
}

/// Lines `moonship theme list` prints, for themes in `dir`.
pub(crate) fn list_lines(dir: Option<&Path>) -> Vec<String> {
    let mut lines: Vec<String> = THEMES
        .iter()
        .map(|theme| format!("{}\t{}\tbuilt-in", theme.name, if theme.is_dark() { "dark" } else { "light" }))
        .collect();
    if let Some(dir) = dir {
        for (name, path) in imported_files(dir) {
            let kind = match read_imported(&path, &name) {
                Some(theme) if theme.is_dark() => "dark",
                Some(_) => "light",
                None => "problems",
            };
            lines.push(format!("{name}\t{kind}\timported"));
        }
    }
    lines
}

/// Imports a Ghostty or iTerm2 theme from `source` (a file path, or a Ghostty
/// theme name looked up in `ghostty_dirs`) into `themes_dir`, returning the
/// name it was kept as.
pub(crate) fn import_into(themes_dir: &Path, ghostty_dirs: &[PathBuf], source: &str, name: Option<&str>) -> Result<String, String> {
    let path = resolve_source(source, ghostty_dirs)?;
    let derived = path
        .file_name()
        .and_then(|file| file.to_str())
        .map(|file| file.strip_suffix(".itermcolors").unwrap_or(file))
        .unwrap_or("");
    let target_name = name.unwrap_or(derived);
    if THEMES.iter().any(|theme| theme.name.eq_ignore_ascii_case(target_name)) {
        return Err(format!("{target_name:?} is a built-in theme's name: give the theme another, as `moonship theme import <file> <name>`"));
    }
    if !is_valid_name(target_name) {
        return Err(format!(
            "{target_name:?} cannot name a theme: a name is 1 to 64 bytes, without / or #, control characters, a leading dot, or spaces at either end; give it another, as `moonship theme import <file> <name>`"
        ));
    }
    let palette = palette_of(&path)?;
    // On a Mac's disk, names that differ in case alone are one file, which a
    // rename over it leaves its old name: it takes the new one first.
    if let Some(old) = std::fs::read_dir(themes_dir).into_iter().flatten().flatten().map(|entry| entry.file_name()).find(|old| {
        old.to_str().is_some_and(|old| old != target_name && old.to_lowercase() == target_name.to_lowercase())
    }) {
        std::fs::rename(themes_dir.join(&old), themes_dir.join(target_name)).map_err(|e| format!("cannot rename {}: {e}", themes_dir.join(&old).display()))?;
    }
    write_whole(&themes_dir.join(target_name), &palette.to_ghostty())?;
    Ok(target_name.to_owned())
}

/// The colors of a Ghostty or iTerm2 theme's file.
pub(crate) fn palette_of(path: &Path) -> Result<Palette, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let palette = if desktop::plist::parse(&bytes).is_ok() {
        Palette::from_iterm(&bytes).map_err(|reason| format!("{}: {reason}", path.display()))?
    } else {
        let text = std::str::from_utf8(&bytes).map_err(|_| format!("{}: not valid UTF-8", path.display()))?;
        Palette::from_ghostty(text)
            .map_err(|problems| problems.iter().map(|problem| crate::settings::told(path, problem)).collect::<Vec<_>>().join("\nmoonship: "))?
    };
    // A file with no colors, as an app's Info.plist, is not a theme.
    if palette == Palette::default() { Err(format!("{}: no colors in it", path.display())) } else { Ok(palette) }
}

/// Keeps a theme in `themes_dir` that nobody gave a name, and tells the one it
/// has there: `name`, or the next free one where that is another theme's, as
/// it may be one that the person wrote.
pub(crate) fn add_to(themes_dir: &Path, name: &str, palette: &Palette) -> Result<String, String> {
    let text = palette.to_ghostty();
    let known = match std::fs::read_dir(themes_dir) {
        Ok(entries) => entries.filter_map(|entry| entry.map(|entry| entry.file_name().into_string().ok()).transpose()).collect::<Result<Vec<_>, _>>(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    };
    let known = known.map_err(|e| format!("Cannot read {}: {}.", themes_dir.display(), crate::store::words(&e)))?;
    for n in 1u32.. {
        let base = &name[..name.floor_char_boundary(58)];
        let name = if n == 1 { name.to_owned() } else { format!("{} {n}", base.trim_end()) };
        if !is_valid_name(&name) {
            return Err(format!("{name:?} cannot name a theme."));
        }
        // On a Mac's disk two that differ in case alone are one file.
        match known.iter().find(|known| known.to_lowercase() == name.to_lowercase()) {
            Some(same) if std::fs::read(themes_dir.join(same)).is_ok_and(|held| held == text.as_bytes()) => return Ok(same.clone()),
            Some(_) => {}
            None => {
                let file = crate::store::Store::new(themes_dir.join(&name));
                return file.change(|_| true, |held| match held {
                    None => Ok((crate::store::New::Bytes(text.clone().into_bytes()), name.clone())),
                    Some(_) => Err(format!("Another program just made {}. Try again.", file.path().display())),
                });
            }
        }
    }
    unreachable!("there is a free number")
}

/// Resolves an import argument: a path if it contains `/` or names an existing
/// file, otherwise a Ghostty theme name searched in `ghostty_dirs`.
fn resolve_source(source: &str, ghostty_dirs: &[PathBuf]) -> Result<PathBuf, String> {
    let as_path = Path::new(source);
    if source.contains('/') || as_path.is_file() {
        return Ok(as_path.to_path_buf());
    }
    if !source.is_empty() && source != "." && source != ".." {
        for dir in ghostty_dirs {
            let candidate = dir.join(source);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(format!("cannot find {source:?} as a file or a Ghostty theme"))
}

/// Writes a theme file whole by renaming a new file over it, so nothing ever
/// reads it half written.
fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let folder = target.parent().ok_or_else(|| format!("{} has no folder", target.display()))?;
    std::fs::create_dir_all(folder).map_err(|e| format!("cannot make {}: {e}", folder.display()))?;
    let new = folder.join(format!(".theme.{}", std::process::id()));
    std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, &target)).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        format!("cannot write {}: {e}", target.display())
    })
}

/// Removes an imported theme called `name` from `themes_dir`.
pub(crate) fn remove_from(themes_dir: &Path, name: &str) -> Result<(), String> {
    if is_builtin(name) {
        return Err(format!("{name:?} is a built-in theme and cannot be removed"));
    }
    if !is_valid_name(name) {
        return Err(format!("no imported theme called {name:?}"));
    }
    let path = exact_file(themes_dir, name).ok_or_else(|| format!("no imported theme called {name:?}"))?;
    std::fs::remove_file(&path).map_err(|e| format!("cannot remove {}: {e}", path.display()))
}

/// The `theme list` command.
pub fn run_list() -> Result<(), String> {
    for line in list_lines(folder().as_deref()) {
        println!("{line}");
    }
    Ok(())
}

/// The `theme import` command.
pub fn run_import(source: &str, name: Option<&str>) -> Result<(), String> {
    let dir = folder().ok_or("no themes folder: neither MOONSHIP_SETTINGS nor HOME is set")?;
    let kept = import_into(&dir, &ghostty_theme_dirs(), source, name)?;
    println!("{kept}");
    Ok(())
}

/// The `theme remove` command.
pub fn run_remove(name: &str) -> Result<(), String> {
    let dir = folder().ok_or("no themes folder: neither MOONSHIP_SETTINGS nor HOME is set")?;
    remove_from(&dir, name)
}

/// Where Ghostty looks for named theme files, in order.
pub(crate) fn ghostty_theme_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    if let Some(config) = config.or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config"))) {
        dirs.push(config.join("ghostty").join("themes"));
    }
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/Applications/Ghostty.app/Contents/Resources/ghostty/themes"));
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Applications/Ghostty.app/Contents/Resources/ghostty/themes"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        if let Some(data) = data.or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))) {
            dirs.push(data.join("ghostty/themes"));
        }
        let roots = std::env::var_os("XDG_DATA_DIRS").filter(|dirs| !dirs.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        dirs.extend(std::env::split_paths(&roots).filter(|p| p.is_absolute()).map(|p| p.join("ghostty/themes")));
    }
    dirs
}

impl Theme {
    pub fn named(name: &str) -> Option<Theme> {
        Self::named_in(folder().as_deref(), name)
    }

    pub(crate) fn named_in(dir: Option<&Path>, name: &str) -> Option<Theme> {
        if let Some(theme) = THEMES.into_iter().find(|t| t.name == name) {
            return Some(theme);
        }
        if !is_valid_name(name) {
            return None;
        }
        let path = exact_file(dir?, name)?;
        read_imported(&path, name)
    }

    /// What the settings screen calls the theme: a built-in by its own
    /// word, an imported one by its name.
    pub fn label(&self) -> &'static str {
        match self.name {
            "light" => "Light",
            "dark" => "Dark",
            "slate" => "Slate",
            "oled" => "OLED",
            name => name,
        }
    }

    pub fn from_palette(name: &str, palette: &Palette) -> Theme {
        let background = palette.background.unwrap_or(SLATE.background);
        let base = if is_dark_background(background) { SLATE } else { LIGHT };
        let foreground = palette.foreground.unwrap_or(base.foreground);
        let cursor = palette.cursor.unwrap_or(foreground);
        let selection = palette.selection_background.unwrap_or(base.selection);
        // Indexed colors 16 to 255 are not taken; Theme::color computes the cube and grays.
        let colors = std::array::from_fn(|i| palette.indexed.get(&(i as u8)).copied().unwrap_or(base.palette[i]));
        Theme { name: intern(name), background, foreground, cursor, selection, palette: colors, chrome: chrome_for(background, foreground) }
    }

    /// Whether the theme is a dark one: its background darker than gray.
    pub fn is_dark(&self) -> bool {
        is_dark_background(self.background)
    }

    /// Whether it is the OLED look: true black, where an edge parts what
    /// floats from what is under it and no shadow can.
    pub fn is_black(&self) -> bool {
        self.background == [0, 0, 0]
    }

    /// The planes things lie on, from the ground up: 0 the Terminals' and
    /// a page's ground, 1 the list beside them and a group of rows, 2 what
    /// floats and a control's face. Each a step lighter in a dark look; in
    /// light, the ground and what floats white, a group a touch grey.
    pub fn plane(&self, level: u8) -> Rgb {
        match level {
            0 => self.background,
            1 if self.is_black() => [0x0b, 0x0b, 0x0c],
            1 if !self.is_dark() => [0xf7, 0xf7, 0xf8],
            1 => self.chrome.window,
            _ => self.chrome.card,
        }
    }

    /// The one-pixel edge of anything that floats, of a group and of a
    /// control: white at 9 % in the dark look, 13 % on OLED; black at 11 %
    /// in light.
    pub fn edge(&self) -> Rgba {
        match (self.is_dark(), self.is_black()) {
            (false, _) => [0, 0, 0, 0x1c],
            (true, true) => [0xff, 0xff, 0xff, 0x21],
            (true, false) => [0xff, 0xff, 0xff, 0x17],
        }
    }

    /// The edge of a control that is off and empty, a switch or a check
    /// box, which must be seen on white: stronger than `edge`.
    pub fn strong_edge(&self) -> Rgba {
        match (self.is_dark(), self.is_black()) {
            (false, _) => [0, 0, 0, 0x33],
            (true, true) => [0xff, 0xff, 0xff, 0x29],
            (true, false) => [0xff, 0xff, 0xff, 0x1f],
        }
    }

    /// A row or a control under the pointer, a chosen segment, a row of a
    /// menu the keys are on.
    pub fn over(&self) -> Rgba {
        match (self.is_dark(), self.is_black()) {
            (false, _) => [0, 0, 0, 0x0d],
            (true, true) => [0xff, 0xff, 0xff, 0x12],
            (true, false) => [0xff, 0xff, 0xff, 0x0f],
        }
    }

    /// What is selected in a field that does not have the keys: gray, as the
    /// system draws it, so that the field with the keys is the one in color.
    pub fn selected_idle(&self) -> Rgba {
        let [r, g, b] = self.chrome.label;
        [r, g, b, if self.is_dark() { 0x30 } else { 0x1f }]
    }

    /// What dims the window behind a dialog or a page.
    pub fn scrim(&self) -> Rgba {
        match (self.is_dark(), self.is_black()) {
            (false, _) => [0, 0, 0, 0x38],
            (true, true) => [0, 0, 0, 0x9e],
            (true, false) => [0, 0, 0, 0x73],
        }
    }

    /// The shadow what floats casts, as dark as it is: none on black,
    /// where the edge does that work.
    pub fn shadow_ink(&self) -> Option<Rgba> {
        match (self.is_dark(), self.is_black()) {
            (_, true) => None,
            (true, false) => Some([0, 0, 0, 0x80]),
            (false, _) => Some([0, 0, 0, 0x24]),
        }
    }

    /// Red words, for what destroys; green, for what is done.
    pub fn danger(&self) -> Rgb {
        if self.is_dark() { [0xff, 0x69, 0x61] } else { [0xc9, 0x34, 0x2b] }
    }

    /// What is said on the ground of a chosen thing, and the name of what
    /// can be chosen in its place: between the label and the secondary,
    /// which is too pale for small words on such a ground.
    pub fn said(&self) -> Rgb {
        let c = &self.chrome;
        std::array::from_fn(|i| ((u16::from(c.label[i]) + 2 * u16::from(c.secondary[i])) / 3) as u8)
    }

    /// Moonship's blue, as light as the theme needs it.
    pub fn accent(&self) -> Rgb {
        match self.is_dark() {
            false => LIGHT.chrome.status[1],
            true if self.background == [0, 0, 0] => OLED.chrome.status[1],
            true => DARK.chrome.status[1],
        }
    }

    /// Moonship's blue as a fill that white words and signs lie on: the
    /// accent, but for the dark looks whose own is as light as blue words
    /// need it, too light for white to be read on.
    pub fn blue(&self) -> Rgb {
        if self.is_dark() { OLED.chrome.status[1] } else { self.accent() }
    }

    /// A project's color, for the letters of its name and the tile under
    /// them: one of `HUES`.
    pub fn hue(&self, hue: usize) -> (Rgb, Rgba) {
        let (dark, light, [r, g, b]) = [
            ([0x91, 0xb2, 0xff], [0x24, 0x52, 0xd6], [0x4f, 0x7d, 0xff]),
            ([0xff, 0xb8, 0x6b], [0x9d, 0x56, 0x00], [0xff, 0x9f, 0x0a]),
            ([0xd7, 0xa6, 0xff], [0x76, 0x4b, 0xb8], [0xbf, 0x5a, 0xf2]),
            ([0x8f, 0xe0, 0xff], [0x0b, 0x6f, 0x96], [0x4c, 0xbe, 0xf0]),
            ([0xff, 0x9d, 0x95], [0xb4, 0x34, 0x2b], [0xff, 0x45, 0x3a]),
            ([0x8b, 0xe3, 0xa4], [0x1c, 0x75, 0x39], [0x30, 0xd1, 0x58]),
            ([0xff, 0x9c, 0xcf], [0xb2, 0x2e, 0x6b], [0xff, 0x5f, 0xa8]),
            ([0xee, 0xd4, 0x72], [0x78, 0x5f, 0x00], [0xff, 0xcc, 0x00]),
        ][hue % HUES];
        if self.is_dark() { (dark, [r, g, b, 0x2b]) } else { (light, [r, g, b, 0x22]) }
    }

    /// An agent's tile where it is chosen or managed, and its glyph on it:
    /// its maker's colour, faint over a card, under a lighter tone of it;
    /// in a light theme a pale tint under a dark one. Agents without a
    /// colour of their own, and the shell (`None`), have a plain tile.
    pub fn agent_tint(&self, agent: Option<crate::agents::Agent>) -> (Rgb, Rgb) {
        use crate::agents::Agent;
        let c = &self.chrome;
        // A colour over the card, as much of it as `alpha`.
        let over = |color: Rgb, alpha: f64| -> Rgb { std::array::from_fn(|i| (f64::from(c.card[i]) + alpha * (f64::from(color[i]) - f64::from(c.card[i]))).round() as u8) };
        let plain = match (self.is_dark(), self.background == [0, 0, 0]) {
            (false, _) => over([20, 40, 90], 0.07),
            (true, true) => over([0xff; 3], 0.11),
            (true, false) => over([0xff; 3], 0.09),
        };
        match (agent, self.is_dark()) {
            (Some(Agent::Claude), true) => (over([217, 119, 87], 0.22), [0xee, 0x9a, 0x7b]),
            (Some(Agent::Claude), false) => ([0xfb, 0xe3, 0xd9], [0xb9, 0x53, 0x2f]),
            (Some(Agent::Antigravity), true) => (over([110, 140, 255], 0.22), [0x93, 0xab, 0xff]),
            (Some(Agent::Antigravity), false) => ([0xdf, 0xe6, 0xff], [0x3d, 0x5b, 0xd6]),
            (Some(Agent::Pi), true) => (over([170, 130, 255], 0.20), [0xc0, 0xa8, 0xff]),
            (Some(Agent::Pi), false) => ([0xec, 0xe4, 0xff], [0x6a, 0x45, 0xc4]),
            (Some(Agent::OpenCode | Agent::Acp(_)), _) => (plain, c.secondary),
            (Some(Agent::Codex) | None, _) => (plain, c.label),
        }
    }

    // Small text is read over both the plain and the selected card.
    // The brighter status dots used in the sidebar don't have enough contrast here.
    pub fn status_label(&self, status: &str) -> Rgb {
        match (self.is_dark(), status) {
            (true, "blocked") => [255, 181, 75],
            (true, "error") => [255, 138, 132],
            (true, "done") => [87, 219, 132],
            (true, "working") => [123, 188, 255],
            (false, "blocked") => [143, 72, 0],
            (false, "error") => [177, 34, 44],
            (false, "done") => [17, 106, 54],
            (false, "working") => [19, 92, 184],
            _ => self.chrome.secondary,
        }
    }

    /// The colors of the match a find in a Terminal shows, ink and
    /// background: black on yellow, as macOS marks it, in every theme.
    pub fn found(&self) -> (Rgb, Rgb) {
        ([0, 0, 0], FOUND)
    }

    /// The background of the other matches on `ground`, a cell's own: a
    /// little of that yellow, its text in the ink it has.
    pub fn found_too(&self, ground: Rgb) -> Rgb {
        let part = if self.is_dark() { 0.3 } else { 0.45 };
        std::array::from_fn(|i| (f64::from(ground[i]) + (f64::from(FOUND[i]) - f64::from(ground[i])) * part).round() as u8)
    }

    /// What a color looks like in this theme; `default` stands for
    /// `Color::DEFAULT`.
    pub fn color(&self, color: Color, default: Rgb) -> Rgb {
        match color.kind() {
            ColorKind::Default => default,
            ColorKind::Rgb(r, g, b) => [r, g, b],
            ColorKind::Indexed(i @ 0..16) => self.palette[usize::from(i)],
            // The 6x6x6 cube, as xterm defines it.
            ColorKind::Indexed(i @ 16..232) => {
                let level = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
                let i = i - 16;
                [level(i / 36), level(i / 6 % 6), level(i % 6)]
            }
            // The 24 grays.
            ColorKind::Indexed(i) => {
                let gray = 8 + 10 * (i - 232);
                [gray, gray, gray]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn an_agents_tile_is_its_makers_colour_over_the_card_and_a_pale_tint_in_light() {
        use crate::agents::Agent;
        // A fifth of Claude's orange over the OLED card, under a lighter
        // tone of it. The card is the drawing's second plane since 0.29.
        assert_eq!(OLED.agent_tint(Some(Agent::Claude)), ([63, 41, 36], [0xee, 0x9a, 0x7b]));
        assert_eq!(LIGHT.agent_tint(Some(Agent::Claude)), ([0xfb, 0xe3, 0xd9], [0xb9, 0x53, 0x2f]));
        // Codex and the shell have the plain tile, with the label's ink;
        // OpenCode the secondary's.
        assert_eq!(DARK.agent_tint(Some(Agent::Codex)), DARK.agent_tint(None));
        assert_eq!(DARK.agent_tint(None).1, DARK.chrome.label);
        assert_eq!(DARK.agent_tint(Some(Agent::OpenCode)).1, DARK.chrome.secondary);
        // Each one's tile is lighter than the card in a dark theme, darker
        // in a light one.
        let sum = |c: Rgb| c.iter().map(|&v| u32::from(v)).sum::<u32>();
        for agent in crate::agents::OFFERED.map(Some).into_iter().chain([None]) {
            assert!(sum(OLED.agent_tint(agent).0) > sum(OLED.chrome.card), "{agent:?}");
            assert!(sum(LIGHT.agent_tint(agent).0) < sum(LIGHT.chrome.card), "{agent:?}");
        }
    }

    #[test]
    fn names_and_letters_can_be_read_on_what_they_lie_on() {
        let on = |under: Rgb, [r, g, b, alpha]: Rgba| -> Rgb {
            let over = [r, g, b];
            std::array::from_fn(|i| ((u32::from(under[i]) * (255 - u32::from(alpha)) + u32::from(over[i]) * u32::from(alpha)) / 255) as u8)
        };
        for theme in THEMES {
            let c = &theme.chrome;
            for paper in [c.window, on(c.window, c.focus), on(c.window, c.hover), theme.background, on(theme.background, c.tab), c.card] {
                assert!(contrast(c.label, paper) >= 10., "{} label on {paper:?}", theme.name);
                assert!(contrast(c.secondary, paper) >= 4.5, "{} secondary on {paper:?}: {}", theme.name, contrast(c.secondary, paper));
                assert!(contrast(c.tertiary, paper) >= 3.5, "{} tertiary on {paper:?}: {}", theme.name, contrast(c.tertiary, paper));
            }
            // A time or a number is small: where most of them stand it needs
            // more than a sign does.
            for paper in [c.window, theme.background, c.card] {
                assert!(contrast(c.tertiary, paper) >= 4.1, "{} tertiary on {paper:?}: {}", theme.name, contrast(c.tertiary, paper));
            }
            for paper in [c.card, on(c.card, c.tile), c.chosen] {
                assert!(contrast(theme.said(), paper) >= 4.5, "{} said on {paper:?}: {}", theme.name, contrast(theme.said(), paper));
            }
            for hue in 0..HUES {
                let (ink, tint) = theme.hue(hue);
                for row in [c.window, on(c.window, c.focus)] {
                    assert!(contrast(ink, on(row, tint)) >= 4.5, "{} hue {hue}: {}", theme.name, contrast(ink, on(row, tint)));
                }
            }
            assert!(contrast(theme.accent(), c.card) >= 3., "{} accent", theme.name);
            // White lies on the blue of a button, a tick and a count.
            assert!(contrast(theme.blue(), [0xff; 3]) >= 3.6, "{} blue", theme.name);
        }
    }

    #[test]
    fn small_status_labels_contrast_with_plain_selected_and_tinted_cards() {
        for theme in THEMES {
            let c = &theme.chrome;
            let tint = |index: usize, a: u32| -> Rgb {
                std::array::from_fn(|i| {
                    ((u32::from(c.card[i]) * (255 - a) + u32::from(c.status[index][i]) * a) / 255)
                        as u8
                })
            };
            for (index, status) in ["idle", "working", "blocked", "done", "error"]
                .into_iter()
                .enumerate()
            {
                for paper in [c.card, tint(1, 33), tint(index, 25)] {
                    let contrast = contrast(theme.status_label(status), paper);
                    assert!(
                        contrast >= 4.5,
                        "{} {status} on {paper:?} at {contrast}",
                        theme.name
                    );
                }
            }
        }
    }

    #[test]
    fn valid_and_invalid_theme_names() {
        assert!(is_valid_name("Catppuccin Mocha"));
        assert!(is_valid_name("a"));
        assert!(is_valid_name(&"a".repeat(64)));
        assert!(is_valid_name("my-theme_1.0"));
        assert!(is_valid_name("日本語"));
        assert!(is_valid_name("Darkest"));

        assert!(!is_valid_name(""));
        assert!(!is_valid_name(&"a".repeat(65)));
        assert!(!is_valid_name(&"ğ".repeat(33)));
        assert!(!is_valid_name("a/b"));
        assert!(!is_valid_name("/a"));
        assert!(!is_valid_name("a/"));
        assert!(!is_valid_name("."));
        assert!(!is_valid_name(".."));
        assert!(!is_valid_name(".hidden"));
        assert!(!is_valid_name(" leading"));
        assert!(!is_valid_name("trailing "));
        assert!(!is_valid_name("a\tb"));
        assert!(!is_valid_name("a\nb"));
        assert!(!is_valid_name("a\0b"));
        assert!(!is_valid_name("a\x1bb"));
        assert!(!is_valid_name("a\x7fb"));
        // What the settings file could not name, or the settings screen
        // would show as a built-in.
        assert!(!is_valid_name("Theme #2"));
        assert!(!is_valid_name("#"));
        assert!(!is_valid_name("Dark"));
        assert!(!is_valid_name("OLED"));
        assert!(!is_valid_name("light"));

        assert!(is_builtin("light"));
        assert!(is_builtin("dark"));
        assert!(is_builtin("oled"));
        assert!(!is_builtin("Dark"));
        assert!(!is_builtin("Catppuccin Mocha"));
    }

    #[test]
    fn the_chrome_made_from_a_built_ins_background_and_text_is_its_own_within_three_levels() {
        for theme in THEMES {
            let made = chrome_for(theme.background, theme.foreground);
            let own = theme.chrome;
            for (what, made, own) in [
                ("window", made.window, own.window),
                ("label", made.label, own.label),
                ("secondary", made.secondary, own.secondary),
                ("tertiary", made.tertiary, own.tertiary),
                ("lifted", made.lifted, own.lifted),
                ("card", made.card, own.card),
                ("chosen", made.chosen, own.chosen),
            ] {
                assert!(made.iter().zip(own).all(|(&a, b)| a.abs_diff(b) <= 3), "{} {what}: {made:?}, not {own:?}", theme.name);
            }
            let (made, own) = (made.focus, own.focus);
            assert!(made.iter().zip(own).all(|(&a, b)| a.abs_diff(b) <= 3), "{} focus: {made:?}, not {own:?}", theme.name);
            let unmade = |chrome: Chrome| (chrome.focus_shadow, chrome.hover, chrome.tab, chrome.tile, chrome.group, chrome.rule, chrome.edge, chrome.dim, chrome.status, chrome.shadow);
            assert_eq!(unmade(chrome_for(theme.background, theme.foreground)), unmade(theme.chrome), "{}", theme.name);
        }
        // Another theme's is its own: tinted with its colors, lighter than its
        // background on dark, darker on light.
        let night = chrome_for([0x12, 0x24, 0x36], [0xe0, 0xf0, 0xff]);
        assert_eq!((night.window, night.label, night.card), ([0x19, 0x2b, 0x3d], [0xe0, 0xf0, 0xff], [0x24, 0x36, 0x47]));
        let paper = chrome_for([0xf0, 0xe8, 0xd8], [0x1a, 0x1a, 0x1f]);
        assert_eq!((paper.window, paper.focus, paper.card), ([0xe6, 0xde, 0xcf], [0xf0, 0xe8, 0xd8, 0xff], [0xf0, 0xe8, 0xd8]));
    }

    #[test]
    fn interned_theme_names_share_one_allocation() {
        let first_name = String::from("Interned Theme Test");
        let second_name = String::from("Interned Theme Test");
        assert!(!std::ptr::eq(first_name.as_ptr(), second_name.as_ptr()));
        let first = Theme::from_palette(&first_name, &Palette::default());
        let second = Theme::from_palette(&second_name, &Palette::default());
        assert_eq!(first.name, "Interned Theme Test");
        assert!(std::ptr::eq(first.name, second.name));
    }

    #[test]
    fn from_palette_fills_missing_colors_from_the_matching_builtin() {
        // Empty palette falls back to the blue-grey dark of before 0.29, Slate:
        // an imported theme looks as it did.
        let empty = Theme::from_palette("empty", &Palette::default());
        assert_eq!(empty.background, SLATE.background);
        assert_eq!(empty.foreground, SLATE.foreground);
        assert_eq!(empty.cursor, SLATE.foreground);
        assert_eq!(empty.selection, SLATE.selection);
        assert_eq!(empty.palette, SLATE.palette);
        assert_eq!(empty.chrome, chrome_for(SLATE.background, SLATE.foreground));

        // Light background alone falls back to light built-in.
        let light_only = Theme::from_palette("light-only", &Palette { background: Some([0xf8, 0xf8, 0xf8]), ..Palette::default() });
        assert!(!light_only.is_dark());
        assert_eq!(light_only.background, [0xf8, 0xf8, 0xf8]);
        assert_eq!(light_only.foreground, LIGHT.foreground);
        assert_eq!(light_only.cursor, LIGHT.foreground);
        assert_eq!(light_only.selection, LIGHT.selection);
        assert_eq!(light_only.palette, LIGHT.palette);
        assert_eq!(light_only.chrome, chrome_for([0xf8, 0xf8, 0xf8], LIGHT.foreground));

        // Cursor falls back to the palette's foreground when cursor is absent.
        let custom_fg = Theme::from_palette(
            "custom-fg",
            &Palette { background: Some([0x10, 0x10, 0x20]), foreground: Some([0xee, 0xdd, 0xcc]), ..Palette::default() },
        );
        assert_eq!(custom_fg.cursor, [0xee, 0xdd, 0xcc]);
        assert_eq!(custom_fg.chrome, chrome_for([0x10, 0x10, 0x20], [0xee, 0xdd, 0xcc]));

        // Explicit cursor, selection, and indexed 0..16 override; 16..255 are not taken.
        let full = Theme::from_palette(
            "custom-light",
            &Palette {
                background: Some([0xf0, 0xf0, 0xe8]),
                foreground: Some([0x20, 0x20, 0x20]),
                cursor: Some([0xcc, 0x22, 0x11]),
                cursor_text: Some([0xff, 0xff, 0xff]),
                selection_background: Some([0xaa, 0xbb, 0xcc]),
                selection_foreground: Some([0x00, 0x00, 0x00]),
                indexed: BTreeMap::from([(0, [1, 2, 3]), (15, [250, 251, 252]), (200, [9, 9, 9])]),
            },
        );
        let copy = full;
        assert_eq!(copy, full);
        assert_eq!(full.cursor, [0xcc, 0x22, 0x11]);
        assert_eq!(full.selection, [0xaa, 0xbb, 0xcc]);
        assert_eq!(full.palette[0], [1, 2, 3]);
        assert_eq!(full.palette[1], LIGHT.palette[1]);
        assert_eq!(full.palette[15], [250, 251, 252]);
        assert_eq!(full.chrome, chrome_for([0xf0, 0xf0, 0xe8], [0x20, 0x20, 0x20]));
        // Indexed 200 stays the computed xterm cube color, not [9, 9, 9].
        assert_ne!(full.color(Color::indexed(200), full.foreground), [9, 9, 9]);
    }

    #[test]
    fn named_in_prefers_builtins_matches_exact_case_and_skips_broken_files() {
        let dir = std::env::temp_dir().join(format!("ms-theme-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A file with a built-in name is never read.
        std::fs::write(dir.join("dark"), "background = #ff0000\n").unwrap();
        std::fs::write(dir.join("Catppuccin Mocha"), "background = #1e1e2e\nforeground = #cdd6f4\n").unwrap();
        std::fs::write(dir.join("Alpha"), "background = #f5f5f5\n").unwrap();
        std::fs::write(dir.join("Broken"), "background = red\n").unwrap();
        std::fs::write(dir.join(".hidden"), "background = #112233\n").unwrap();
        std::fs::create_dir_all(dir.join("Subdir")).unwrap();

        assert_eq!(Theme::named_in(Some(&dir), "dark"), Some(DARK));
        let mocha = Theme::named_in(Some(&dir), "Catppuccin Mocha").unwrap();
        assert_eq!(mocha.name, "Catppuccin Mocha");
        assert_eq!(mocha.background, [0x1e, 0x1e, 0x2e]);
        assert_eq!(mocha.foreground, [0xcd, 0xd6, 0xf4]);
        // Exact filename match even on case-insensitive APFS.
        assert_eq!(Theme::named_in(Some(&dir), "catppuccin mocha"), None);
        assert_eq!(Theme::named_in(Some(&dir), "Broken"), None);
        assert_eq!(Theme::named_in(Some(&dir), ".hidden"), None);
        assert_eq!(Theme::named_in(Some(&dir), "Subdir"), None);
        assert_eq!(Theme::named_in(Some(&dir), "../outside"), None);
        assert_eq!(available_names_in(Some(&dir)), vec!["light", "dark", "slate", "oled", "Alpha", "Catppuccin Mocha"]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_import_replace_and_remove_work_and_refuse_bad_inputs() {
        let root = std::env::temp_dir().join(format!("ms-theme-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let themes = root.join("themes");
        let ghostty = root.join("ghostty-themes");
        std::fs::create_dir_all(&ghostty).unwrap();

        // Listing when the themes folder does not exist returns built-ins alone
        // and does not create the folder.
        assert_eq!(
            list_lines(Some(&themes)),
            vec!["light\tlight\tbuilt-in", "dark\tdark\tbuilt-in", "slate\tdark\tbuilt-in", "oled\tdark\tbuilt-in"]
        );
        assert!(!themes.exists());

        // Import a Ghostty file by path (default name = file name).
        let ghostty_file = root.join("Solar Dark");
        std::fs::write(&ghostty_file, "background = #101418\nforeground = #e0e4e8\n").unwrap();
        let kept = import_into(&themes, std::slice::from_ref(&ghostty), ghostty_file.to_str().unwrap(), None).unwrap();
        assert_eq!(kept, "Solar Dark");

        // Import an iTerm2 XML plist (strips `.itermcolors` extension).
        let iterm_file = root.join("Daylight.itermcolors");
        let xml = concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<plist version=\"1.0\"><dict>\n",
            "<key>Background Color</key><dict>",
            "<key>Red Component</key><real>0.95</real>",
            "<key>Green Component</key><real>0.95</real>",
            "<key>Blue Component</key><real>0.9</real>",
            "<key>Color Space</key><string>sRGB</string>",
            "</dict>\n</dict></plist>\n",
        );
        std::fs::write(&iterm_file, xml).unwrap();
        let kept = import_into(&themes, std::slice::from_ref(&ghostty), iterm_file.to_str().unwrap(), None).unwrap();
        assert_eq!(kept, "Daylight");

        // Import a Ghostty theme by name from ghostty_dirs, with an explicit override name.
        std::fs::write(ghostty.join("From Ghostty"), "background = #221133\n").unwrap();
        let kept = import_into(&themes, std::slice::from_ref(&ghostty), "From Ghostty", Some("Renamed")).unwrap();
        assert_eq!(kept, "Renamed");

        // Put a broken file by hand and check list marks it as `problems`.
        std::fs::write(themes.join("Broken"), "background = red\n").unwrap();
        assert_eq!(
            list_lines(Some(&themes)),
            vec![
                "light\tlight\tbuilt-in",
                "dark\tdark\tbuilt-in",
                "slate\tdark\tbuilt-in",
                "oled\tdark\tbuilt-in",
                "Broken\tproblems\timported",
                "Daylight\tlight\timported",
                "Renamed\tdark\timported",
                "Solar Dark\tdark\timported",
            ]
        );

        // Replacing an existing imported theme succeeds and updates its colors.
        std::fs::write(&ghostty_file, "background = #fefefe\n").unwrap();
        assert_eq!(import_into(&themes, std::slice::from_ref(&ghostty), ghostty_file.to_str().unwrap(), None).unwrap(), "Solar Dark");
        assert!(!Theme::named_in(Some(&themes), "Solar Dark").unwrap().is_dark());

        // Refusals: built-in names, invalid names, bad Ghostty file with line numbers, missing source.
        assert!(import_into(&themes, std::slice::from_ref(&ghostty), ghostty_file.to_str().unwrap(), Some("dark")).is_err());
        assert!(import_into(&themes, std::slice::from_ref(&ghostty), ghostty_file.to_str().unwrap(), Some("bad/name")).is_err());
        assert!(import_into(&themes, std::slice::from_ref(&ghostty), ghostty_file.to_str().unwrap(), Some(".dot")).is_err());
        assert!(import_into(&themes, std::slice::from_ref(&ghostty), ghostty_file.to_str().unwrap(), Some(" padded")).is_err());
        assert!(import_into(&themes, std::slice::from_ref(&ghostty), "no-such-ghostty-theme", None).is_err());
        let bad_ghostty = root.join("bad-ghostty");
        std::fs::write(&bad_ghostty, "background = #112233\nforeground = blue\n").unwrap();
        let err = import_into(&themes, std::slice::from_ref(&ghostty), bad_ghostty.to_str().unwrap(), Some("Bad")).unwrap_err();
        assert!(err.contains(":2:") && err.contains("#rrggbb"), "{err}");
        // A name the settings could not hold, or a built-in's in another
        // case, is refused with how to give another; so is a file with no
        // colors in it, as an app's Info.plist.
        let hashed = root.join("Theme #2");
        std::fs::write(&hashed, "background = #112233\n").unwrap();
        let err = import_into(&themes, std::slice::from_ref(&ghostty), hashed.to_str().unwrap(), None).unwrap_err();
        assert!(err.contains("\"Theme #2\" cannot name a theme") && err.contains("moonship theme import <file> <name>"), "{err}");
        assert_eq!(import_into(&themes, std::slice::from_ref(&ghostty), hashed.to_str().unwrap(), Some("Theme 2")).unwrap(), "Theme 2");
        let err = import_into(&themes, std::slice::from_ref(&ghostty), hashed.to_str().unwrap(), Some("OLED")).unwrap_err();
        assert!(err.contains("built-in theme's name"), "{err}");
        let plist = root.join("Info.plist");
        std::fs::write(&plist, "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>CFBundleName</key><string>App</string></dict></plist>").unwrap();
        let err = import_into(&themes, std::slice::from_ref(&ghostty), plist.to_str().unwrap(), Some("App")).unwrap_err();
        assert!(err.ends_with("Info.plist: no colors in it"), "{err}");
        let empty = root.join("Empty");
        std::fs::write(&empty, "# nothing\nfont-size = 12\n").unwrap();
        assert!(import_into(&themes, std::slice::from_ref(&ghostty), empty.to_str().unwrap(), None).unwrap_err().ends_with("no colors in it"));
        assert!(!themes.join("App").exists() && !themes.join("Empty").exists());
        // Imported again under a name that differs in case alone, a theme
        // takes the new name, on a Mac's disk too.
        assert_eq!(import_into(&themes, std::slice::from_ref(&ghostty), hashed.to_str().unwrap(), Some("THEME 2")).unwrap(), "THEME 2");
        let names: Vec<String> = std::fs::read_dir(&themes).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).filter(|name| name.eq_ignore_ascii_case("theme 2")).collect();
        assert_eq!(names, ["THEME 2"]);
        assert!(Theme::named_in(Some(&themes), "THEME 2").is_some());

        // Removing built-ins or missing themes is refused; removing imported succeeds.
        assert!(remove_from(&themes, "light").is_err());
        assert!(remove_from(&themes, "dark").is_err());
        assert!(remove_from(&themes, "oled").is_err());
        assert!(remove_from(&themes, "No Such Theme").is_err());
        // Wrong case must not delete "Daylight" on case-insensitive APFS.
        assert!(remove_from(&themes, "daylight").is_err());
        assert!(Theme::named_in(Some(&themes), "Daylight").is_some());
        remove_from(&themes, "Daylight").unwrap();
        assert!(Theme::named_in(Some(&themes), "Daylight").is_none());

        let _ = std::fs::remove_dir_all(&root);
    }
}
