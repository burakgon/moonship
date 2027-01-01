//! A terminal's look brought over: Ghostty's config, and iTerm2's default
//! profile. Read first, beside the window, to say what would be taken;
//! taken only when the person presses for it: the themes are imported as
//! `moonship theme import` does, and the settings written one line each.
//!
//! Orca reads Ghostty's config the same way (`src/main/ghostty/`): one
//! `key = value` a line, later files over earlier ones; what Moonship has
//! no setting for is named, never taken.
use crate::palette::Palette;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Ghostty,
    ITerm,
}

impl Source {
    pub fn title(self) -> &'static str {
        match self {
            Source::Ghostty => "Ghostty",
            Source::ITerm => "iTerm2",
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            Source::Ghostty => "ghostty",
            Source::ITerm => "iterm",
        }
    }
}

/// A theme to bring: a Ghostty theme's file, or colors read from a config
/// or a profile; and the name it is kept as.
#[derive(Clone, Debug, PartialEq)]
pub enum Colors {
    File(PathBuf),
    Palette(Palette),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub colors: Colors,
}

/// What would be taken of a terminal's settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The theme, or one for the light appearance and one for the dark.
    pub themes: Vec<Theme>,
    pub font: Option<String>,
    pub size: Option<f64>,
    /// What the Option key does, as Moonship's setting names it.
    pub option: Option<&'static str>,
    /// Settings Moonship has no place for, by their names.
    pub left: Vec<String>,
    /// What is in it and cannot be taken here: a font not installed.
    pub problems: Vec<String>,
}

impl Plan {
    /// What it takes, in a few words each.
    pub fn said(&self) -> Vec<String> {
        let mut said = Vec::new();
        match self.themes.as_slice() {
            [one] => said.push(format!("Theme {}", one.name)),
            [light, dark] => said.push(format!("Themes {} and {}", light.name, dark.name)),
            _ => {}
        }
        if let Some(font) = &self.font {
            said.push(format!("Font {font}"));
        }
        if let Some(size) = self.size {
            said.push(format!("{} points", size_words(size)));
        }
        if let Some(option) = self.option {
            said.push(match option {
                "alt" => "Option as Alt".to_owned(),
                "left-alt" => "Left Option as Alt".to_owned(),
                "right-alt" => "Right Option as Alt".to_owned(),
                _ => "Option types characters".to_owned(),
            });
        }
        said
    }

    pub fn is_empty(&self) -> bool {
        self.themes.is_empty() && self.font.is_none() && self.size.is_none() && self.option.is_none()
    }
}

fn size_words(size: f64) -> String {
    if size.fract() == 0. { format!("{size:.0}") } else { format!("{size}") }
}

/// What was found of both, read beside the window.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// The file read, and what would be taken of it or why nothing can.
    pub ghostty: Option<(PathBuf, Result<Plan, String>)>,
    pub iterm: Option<(PathBuf, Result<Plan, String>)>,
}

impl Found {
    pub fn of(&self, from: Source) -> Option<&(PathBuf, Result<Plan, String>)> {
        match from {
            Source::Ghostty => self.ghostty.as_ref(),
            Source::ITerm => self.iterm.as_ref(),
        }
    }
}

/// Reads both, in `home`, with the fonts of this computer.
pub fn look(home: &Path) -> Found {
    let families = desktop::font::monospaced_families().unwrap_or_default();
    let ghostty = ghostty_files(home);
    let ghostty = (!ghostty.is_empty()).then(|| {
        let text: String = ghostty.iter().filter_map(|file| std::fs::read_to_string(file).ok()).collect::<Vec<_>>().join("\n");
        let file = ghostty.last().cloned().unwrap_or_default();
        let plan = ghostty_plan(&text, &file, &crate::app::theme::ghostty_theme_dirs(), &families);
        (file, plan)
    });
    let iterm = iterm_file(home).filter(|file| file.is_file()).map(|file| {
        let plan = std::fs::read(&file).map_err(|e| format!("Cannot read it: {e}.")).and_then(|bytes| iterm_plan(&bytes, &families));
        (file, plan)
    });
    Found { ghostty, iterm }
}

/// Where Ghostty reads its config, in the order it reads them.
fn ghostty_files(home: &Path) -> Vec<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|dir| dir.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let mut folders = vec![config.join("ghostty")];
    if cfg!(target_os = "macos") {
        folders.push(home.join("Library/Application Support/com.mitchellh.ghostty"));
    }
    folders.iter().flat_map(|folder| [folder.join("config"), folder.join("config.ghostty")]).filter(|file| file.is_file()).collect()
}

fn iterm_file(home: &Path) -> Option<PathBuf> {
    cfg!(target_os = "macos").then(|| home.join("Library/Preferences/com.googlecode.iterm2.plist"))
}

/// A font family as this computer names it, for a name a terminal gives:
/// its family, or a PostScript name as iTerm2 keeps, `JetBrainsMono-Regular`.
fn family(name: &str, families: &[String]) -> Option<String> {
    let squashed = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let wanted = squashed(name);
    let base = name.rsplit_once('-').map_or(name, |(base, _)| base);
    let base = squashed(base);
    families.iter().find(|family| squashed(family) == wanted).or_else(|| families.iter().find(|family| squashed(family) == base)).cloned()
}

/// What Ghostty's config `text`, read from `file`, would give.
pub fn ghostty_plan(text: &str, file: &Path, theme_dirs: &[PathBuf], families: &[String]) -> Result<Plan, String> {
    let mut plan = Plan::default();
    let mut theme: Option<String> = None;
    let mut colors = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (key, value) = (key.trim(), value.trim().trim_matches('"'));
        if key.is_empty() {
            continue;
        }
        match key {
            "theme" => theme = Some(value.to_owned()),
            // The first family is the font; the others are its fallbacks.
            "font-family" if plan.font.is_none() && !plan.problems.iter().any(|p| p.starts_with("Font")) && !value.is_empty() => match family(value, families) {
                Some(found) => plan.font = Some(found),
                None => plan.problems.push(format!("Font {value} is not on this computer.")),
            },
            "font-family" => {}
            "font-size" => plan.size = value.parse::<f64>().ok().filter(|size| size.is_finite()).map(|size| size.clamp(6., 72.)),
            "macos-option-as-alt" => {
                plan.option = match value {
                    "true" => Some("alt"),
                    "left" => Some("left-alt"),
                    "right" => Some("right-alt"),
                    "false" => Some("characters"),
                    _ => plan.option,
                }
            }
            "background" | "foreground" | "palette" | "cursor-color" | "cursor-text" | "selection-background" | "selection-foreground" => colors = true,
            other => {
                if !plan.left.iter().any(|known| known == other) {
                    plan.left.push(other.to_owned());
                }
            }
        }
    }
    match theme.as_deref().map(str::trim).filter(|theme| !theme.is_empty()) {
        Some(theme) => {
            // `light:Name,dark:Name`, or one name for both.
            let pair = theme.split(',').map(str::trim).map(|part| part.strip_prefix("light:").map(|n| (Some(true), n)).or_else(|| part.strip_prefix("dark:").map(|n| (Some(false), n))).unwrap_or((None, part))).collect::<Vec<_>>();
            let named = |light: bool| pair.iter().find(|(kind, _)| *kind == Some(light)).map(|(_, name)| name.trim());
            let names: Vec<&str> = match (named(true), named(false)) {
                (Some(light), Some(dark)) if light != dark => vec![light, dark],
                (Some(one), _) | (_, Some(one)) => vec![one],
                _ => pair.first().map(|(_, name)| name.trim()).into_iter().collect(),
            };
            for name in names {
                match theme_file(name, theme_dirs) {
                    Some(path) => plan.themes.push(Theme { name: kept_name(name), colors: Colors::File(path) }),
                    None => plan.problems.push(format!("Theme {name} was not found among Ghostty's themes.")),
                }
            }
        }
        None if colors => {
            let palette = Palette::from_ghostty(text).map_err(|_| format!("{} has colors Moonship cannot read.", file.display()))?;
            if palette != Palette::default() {
                plan.themes.push(Theme { name: "Ghostty".into(), colors: Colors::Palette(palette) });
            }
        }
        None => {}
    }
    Ok(plan)
}

/// A Ghostty theme's file: a path, or a name in its themes' folders.
fn theme_file(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|path| path.is_file());
    }
    if name.is_empty() || name.contains('/') || name.starts_with('.') {
        return None;
    }
    dirs.iter().map(|dir| dir.join(name)).find(|path| path.is_file())
}

/// The name a theme is kept as: its own, unless a built-in theme has it.
fn kept_name(name: &str) -> String {
    let base = Path::new(name).file_name().and_then(|n| n.to_str()).unwrap_or(name).to_owned();
    match crate::app::theme::is_valid_name(&base) {
        true => base,
        false => format!("Ghostty {}", base.chars().filter(|c| !matches!(c, '/' | '#') && !c.is_control()).collect::<String>().trim()),
    }
}

/// iTerm2 is a Mac's alone: elsewhere there are no preferences of it to
/// read (`iterm_file`), and its property lists' arrays are not read.
#[cfg(not(target_os = "macos"))]
pub fn iterm_plan(_: &[u8], _: &[String]) -> Result<Plan, String> {
    Err("iTerm2 runs on a Mac only.".into())
}

/// What iTerm2's preferences, `bytes`, would give: its default profile's.
#[cfg(target_os = "macos")]
pub fn iterm_plan(bytes: &[u8], families: &[String]) -> Result<Plan, String> {
    use desktop::plist::{self, Value};
    let Value::Dict(root) = plist::parse(bytes)? else { return Err("Its preferences are not a dictionary.".into()) };
    let get = |entries: &[(String, Value)], key: &str| entries.iter().find(|(known, _)| known == key).map(|(_, value)| value.clone());
    let Some(Value::Array(profiles)) = get(&root, "New Bookmarks") else { return Err("It has no profiles.".into()) };
    let profiles: Vec<Vec<(String, Value)>> = profiles.into_iter().filter_map(|profile| if let Value::Dict(entries) = profile { Some(entries) } else { None }).collect();
    let default = match get(&root, "Default Bookmark Guid") {
        Some(Value::String(guid)) => profiles.iter().find(|profile| matches!(get(profile, "Guid"), Some(Value::String(known)) if known == guid)),
        _ => None,
    };
    let Some(profile) = default.or(profiles.first()) else { return Err("It has no profiles.".into()) };
    let name = match get(profile, "Name") {
        Some(Value::String(name)) if !name.trim().is_empty() => name.trim().to_owned(),
        _ => "Default".to_owned(),
    };
    let mut plan = Plan::default();
    let separate = matches!(get(profile, "Use Separate Colors for Light and Dark Mode"), Some(Value::Bool(true)));
    let colors = |suffix: Option<&str>| -> Vec<(String, Value)> {
        profile
            .iter()
            .filter_map(|(key, value)| match suffix {
                Some(suffix) => key.strip_suffix(suffix).map(|key| (key.to_owned(), value.clone())),
                None => (!key.ends_with(" (Light)") && !key.ends_with(" (Dark)")).then(|| (key.clone(), value.clone())),
            })
            .collect()
    };
    let themed = |entries: Vec<(String, Value)>, kind: &str| -> Option<Theme> {
        let palette = Palette::from_iterm_entries(&entries).ok().filter(|palette| *palette != Palette::default())?;
        let words: String = format!("iTerm2 {name}{kind}").chars().filter(|c| !matches!(c, '/' | '#') && !c.is_control()).take(60).collect();
        Some(Theme { name: words.trim().to_owned(), colors: Colors::Palette(palette) })
    };
    if separate {
        plan.themes.extend(themed(colors(Some(" (Light)")), " Light"));
        plan.themes.extend(themed(colors(Some(" (Dark)")), " Dark"));
        if plan.themes.len() != 2 {
            plan.themes.clear();
        }
    }
    if plan.themes.is_empty() {
        plan.themes.extend(themed(colors(None), ""));
    }
    // "JetBrainsMono-Regular 13".
    if let Some(Value::String(font)) = get(profile, "Normal Font")
        && let Some((face, size)) = font.trim().rsplit_once(' ')
    {
        match family(face, families) {
            Some(found) => plan.font = Some(found),
            None => plan.problems.push(format!("Font {face} is not on this computer.")),
        }
        plan.size = size.parse::<f64>().ok().filter(|size| size.is_finite()).map(|size| size.clamp(6., 72.));
    }
    let sends = |key: &str| matches!(get(profile, key), Some(Value::Number(n)) if n == 2.);
    plan.option = Some(match (sends("Option Key Sends"), sends("Right Option Key Sends")) {
        (true, true) => "alt",
        (true, false) => "left-alt",
        (false, true) => "right-alt",
        (false, false) => "characters",
    });
    Ok(plan)
}

/// Takes what a plan has: its themes kept in `themes_dir`, and the
/// settings to write, each with its value, in the order to write them.
pub fn take(plan: &Plan, themes_dir: &Path) -> Result<Vec<(&'static str, String)>, String> {
    let mut names = Vec::new();
    for theme in &plan.themes {
        let palette = match &theme.colors {
            Colors::File(path) => crate::app::theme::palette_of(path)?,
            Colors::Palette(palette) => palette.clone(),
        };
        names.push(crate::app::theme::add_to(themes_dir, &theme.name, &palette)?);
    }
    let mut writes: Vec<(&'static str, String)> = Vec::new();
    if !names.is_empty() {
        writes.push(("theme", names.join("/")));
    }
    if let Some(font) = &plan.font {
        writes.push(("font", font.clone()));
    }
    if let Some(size) = plan.size {
        writes.push(("font-size", size_words(size)));
    }
    if let Some(option) = plan.option {
        writes.push(("option", option.to_owned()));
    }
    Ok(writes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghostty_gives_its_themes_font_and_option_and_names_what_it_leaves() {
        let dir = std::env::temp_dir().join(format!("ms-welcome-ghostty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Rose Pine"), "background = #191724\nforeground = #e0def4\n").unwrap();
        std::fs::write(dir.join("Rose Pine Dawn"), "background = #faf4ed\nforeground = #575279\n").unwrap();
        let families = vec!["JetBrains Mono".to_owned(), "Menlo".to_owned()];
        let text = "# mine\ntheme = light:Rose Pine Dawn,dark:Rose Pine\nfont-family = \"JetBrains Mono\"\nfont-family = Symbols Nerd Font\nfont-size = 14.5\nmacos-option-as-alt = left\ncursor-style = bar\nkeybind = a=b\nkeybind = c=d\nnot a line\n= x\n";
        let plan = ghostty_plan(text, &dir.join("config"), std::slice::from_ref(&dir), &families).unwrap();
        assert_eq!(plan.said(), ["Themes Rose Pine Dawn and Rose Pine", "Font JetBrains Mono", "14.5 points", "Left Option as Alt"]);
        assert_eq!(plan.left, ["cursor-style", "keybind"]);
        let themes = dir.join("themes");
        let writes = take(&plan, &themes).unwrap();
        assert_eq!(writes, [("theme", "Rose Pine Dawn/Rose Pine".to_owned()), ("font", "JetBrains Mono".into()), ("font-size", "14.5".into()), ("option", "left-alt".into())]);
        assert!(themes.join("Rose Pine").is_file() && themes.join("Rose Pine Dawn").is_file());
        // A font not installed, a theme not there, colors of its own.
        let plan = ghostty_plan("font-family = Nope Mono\ntheme = Gone\n", &dir.join("config"), std::slice::from_ref(&dir), &families).unwrap();
        assert!(plan.is_empty() && plan.problems.len() == 2, "{plan:?}");
        let plan = ghostty_plan("background = #101010\nforeground = #f0f0f0\n", &dir.join("config"), &[], &families).unwrap();
        assert_eq!(plan.said(), ["Theme Ghostty"]);
        // Nothing read from outside is a path to write to.
        assert_eq!(kept_name("Dark"), "Ghostty Dark");
        assert!(theme_file("../../etc/passwd", std::slice::from_ref(&dir)).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_font_is_found_by_its_family_or_its_postscript_name() {
        let families = vec!["JetBrains Mono".to_owned(), "MesloLGS NF".to_owned(), "SF Mono".to_owned()];
        assert_eq!(family("JetBrainsMono-Regular", &families).as_deref(), Some("JetBrains Mono"));
        assert_eq!(family("MesloLGS-NF-Regular", &families).as_deref(), Some("MesloLGS NF"));
        assert_eq!(family("SFMono-Regular", &families).as_deref(), Some("SF Mono"));
        assert_eq!(family("jetbrains mono", &families).as_deref(), Some("JetBrains Mono"));
        assert_eq!(family("Courier", &families), None);
    }

    /// Brought over once more it is the one that is there.
    #[test]
    fn colours_that_are_brought_over_leave_a_persons_theme_of_that_name_alone() {
        let dir = std::env::temp_dir().join(format!("ms-existing-theme-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let themes = dir.join("themes");
        std::fs::create_dir_all(&themes).unwrap();
        let mine = "# mine\nbackground = #192939\n";
        for name in ["ghostty", "Rose Pine"] {
            std::fs::write(themes.join(name), mine).unwrap();
        }
        std::fs::write(dir.join("Rose Pine"), "background = #191724\n").unwrap();
        for (text, name) in [("background = #142434\n", "Ghostty 2"), ("background = #152535\n", "Ghostty 3"), ("theme = Rose Pine\n", "Rose Pine 2")] {
            for _ in 0..2 {
                let plan = ghostty_plan(text, &dir.join("config"), std::slice::from_ref(&dir), &[]).unwrap();
                assert_eq!(take(&plan, &themes).unwrap(), [("theme", name.to_owned())]);
            }
        }
        let mut names: Vec<_> = std::fs::read_dir(&themes).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["Ghostty 2", "Ghostty 3", "Rose Pine", "Rose Pine 2", "ghostty"]);
        assert!(["ghostty", "Rose Pine"].iter().all(|name| std::fs::read_to_string(themes.join(name)).unwrap() == mine));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
