//! Settings: what the user chooses, kept in a text file that people and
//! Agents alike read and write, and applied as it is saved. A line is a
//! name, `=` and a value; `#` begins a comment; a later line wins.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::app::theme::{THEMES, Theme};

/// Every setting, by name.
pub const NAMES: [&str; 3] = ["theme", "font-size", "sounds"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The theme while macOS's appearance is light, and while it is dark.
    pub theme: (Theme, Theme),
    /// The Terminals' font size, in points.
    pub font_size: f64,
    /// Whether Alerts sound.
    pub sounds: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { theme: (crate::app::theme::LIGHT, crate::app::theme::DARK), font_size: crate::app::FONT_SIZE, sounds: true }
    }
}

impl Settings {
    /// The settings a file's text gives: each line that is not understood
    /// is a problem, and leaves its setting as it is in `now`; a setting
    /// the file does not name is as by default.
    pub fn parse(text: &str, path: &Path, now: &Settings) -> (Settings, Vec<String>) {
        let mut settings = Settings::default();
        let mut problems = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.split_once('#').map_or(line, |(line, _)| line).trim();
            if line.is_empty() {
                continue;
            }
            let problem = match line.split_once('=') {
                None => format!("not a setting: {line:?}; a setting is a name, =, and a value"),
                Some((name, value)) => match settings.set(name.trim(), value.trim()) {
                    Ok(()) => continue,
                    Err(problem) => {
                        settings.keep(name.trim(), now);
                        problem
                    }
                },
            };
            problems.push(format!("{}:{}: {problem}", path.display(), number + 1));
        }
        (settings, problems)
    }

    fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "theme" => {
                let (light, dark) = value.split_once('/').unwrap_or((value, value));
                self.theme = Theme::named(light.trim()).zip(Theme::named(dark.trim())).ok_or_else(|| {
                    let names: Vec<&str> = THEMES.iter().map(|theme| theme.name).collect();
                    format!("theme is {}, or two as macOS's appearance is light and dark, such as light/oled; not {value:?}", names.join(", "))
                })?;
            }
            "font-size" => {
                self.font_size = value.parse().ok().filter(|size: &f64| (6.0..=72.0).contains(size)).ok_or_else(|| format!("font-size is a size in points from 6 to 72, not {value:?}"))?;
            }
            "sounds" => {
                self.sounds = match value {
                    "on" | "true" => true,
                    "off" | "false" => false,
                    _ => return Err(format!("sounds is on or off, not {value:?}")),
                };
            }
            _ => return Err(format!("no setting called {name:?}; the settings are {}", NAMES.join(", "))),
        }
        Ok(())
    }

    /// Leaves a setting as it is in `now`.
    fn keep(&mut self, name: &str, now: &Settings) {
        match name {
            "theme" => self.theme = now.theme,
            "font-size" => self.font_size = now.font_size,
            "sounds" => self.sounds = now.sounds,
            _ => {}
        }
    }
}

/// The settings as a settings file says them.
impl fmt::Display for Settings {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (light, dark) = self.theme;
        if light == dark {
            writeln!(f, "theme = {}", light.name)?;
        } else {
            writeln!(f, "theme = {}/{}", light.name, dark.name)?;
        }
        writeln!(f, "font-size = {}", self.font_size)?;
        writeln!(f, "sounds = {}", if self.sounds { "on" } else { "off" })
    }
}

/// Where the settings are: `MOONSHIP_SETTINGS`, as tests say, or
/// `moonship/settings` in the user's configuration folder.
pub fn path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MOONSHIP_SETTINGS") {
        return Some(path.into());
    }
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    let config = config.or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("moonship").join("settings"))
}

/// Reads the settings file: None when there is none, which means the
/// defaults.
pub fn read(path: &Path, now: &Settings) -> Result<Option<(Settings, Vec<String>)>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(Settings::parse(&String::from_utf8_lossy(&bytes), path, now))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// The `settings` command: prints the settings the App applies, as a
/// settings file, and tells each problem. False if there are problems.
pub fn run() -> Result<bool, String> {
    let path = path().ok_or("no settings file: neither MOONSHIP_SETTINGS nor HOME is set")?;
    let (settings, problems) = match read(&path, &Settings::default())? {
        Some(read) => {
            println!("# {}", path.display());
            read
        }
        None => {
            println!("# {} (there is none: the defaults)", path.display());
            (Settings::default(), Vec::new())
        }
    };
    print!("{settings}");
    for problem in &problems {
        eprintln!("{problem}");
    }
    Ok(problems.is_empty())
}
