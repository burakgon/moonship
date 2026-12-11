//! Settings: what the user chooses, kept in a text file that people and
//! Agents alike read and write, and applied as it is saved. A line is a
//! name, `=` and a value; `#` begins a comment; a later line wins.

use crate::app::updater::Mode;
use macos::appkit::OptionKey;
use std::fmt;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::app::theme::{THEMES, Theme};
use crate::sys::{EV_ADD, EV_CLEAR, EVFILT_VNODE, Kevent, Kqueue, NOTE_ATTRIB, NOTE_DELETE, NOTE_EXTEND, NOTE_LINK, NOTE_RENAME, NOTE_REVOKE, NOTE_WRITE, O_EVTONLY};

/// Every setting, by name.
pub const NAMES: [&str; 6] = ["theme", "font", "font-size", "sounds", "updates", "option"];

/// What Option does, by the names the settings give it, as Rex names
/// them: Alt on U.S. layouts and typing on the others, typing, Alt, or
/// Alt on one side alone. In the order the settings screen steps through.
pub const OPTION_KEYS: [(OptionKey, &str); 5] = [
    (OptionKey::AltOnUsLayouts, "automatic"),
    (OptionKey::Types, "characters"),
    (OptionKey::Alt, "alt"),
    (OptionKey::LeftAlt, "left-alt"),
    (OptionKey::RightAlt, "right-alt"),
];

/// The name the settings give what Option does.
pub fn option_name(option: OptionKey) -> &'static str {
    OPTION_KEYS.iter().find(|(key, _)| *key == option).map_or("automatic", |(_, name)| name)
}

/// The font by default, which is the system's: macOS keeps it to itself.
pub const SYSTEM_FONT: &str = "SF Mono";

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The theme while macOS's appearance is light, and while it is dark.
    pub theme: (Theme, Theme),
    /// The Terminals' font, by name, and its size in points.
    pub font: String,
    pub font_size: f64,
    /// Whether Alerts sound.
    pub sounds: bool,
    /// What the App does of itself about updates.
    pub updates: Mode,
    /// What Option does to the keys pressed with it.
    pub option: OptionKey,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { theme: (crate::app::theme::LIGHT, crate::app::theme::DARK), font: SYSTEM_FONT.into(), font_size: crate::app::FONT_SIZE, sounds: true, updates: Mode::Download, option: OptionKey::AltOnUsLayouts }
    }
}

impl Settings {
    /// The settings a file's text gives: each line that is not understood
    /// is a problem, told with its number, and leaves its setting as it is
    /// in `now`; a setting the file does not name is as by default.
    pub fn parse(text: &str, now: &Settings) -> (Settings, Vec<Problem>) {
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
            problems.push((number + 1, problem));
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
            "font" => {
                if !value.eq_ignore_ascii_case(SYSTEM_FONT) {
                    match macos::font::Font::named(value, crate::app::FONT_SIZE)? {
                        None => return Err(format!("no font called {value:?} on this Mac")),
                        Some(font) if !font.is_monospaced() => return Err(format!("{value} is not monospaced: a Terminal's letters must all be as wide")),
                        Some(_) => {}
                    }
                }
                self.font = value.into();
            }
            "font-size" => {
                self.font_size = value.parse().ok().filter(|size: &f64| FONT_SIZES.contains(size)).ok_or_else(|| format!("font-size is a size in points from 6 to 72, not {value:?}"))?;
            }
            "sounds" => {
                self.sounds = match value {
                    "on" | "true" => true,
                    "off" | "false" => false,
                    _ => return Err(format!("sounds is on or off, not {value:?}")),
                };
            }
            "updates" => {
                self.updates = match value {
                    "download" => Mode::Download,
                    "check" => Mode::Check,
                    "off" => Mode::Off,
                    _ => return Err(format!("updates is download, check or off, not {value:?}")),
                };
            }
            "option" => {
                self.option = OPTION_KEYS.iter().find(|(_, name)| *name == value).map(|(key, _)| *key).ok_or_else(|| {
                    let names: Vec<&str> = OPTION_KEYS.iter().map(|(_, name)| *name).collect();
                    format!("option is {}, not {value:?}", names.join(", "))
                })?;
            }
            _ => return Err(format!("no setting called {name:?}; the settings are {}", NAMES.join(", "))),
        }
        Ok(())
    }

    /// Leaves a setting as it is in `now`.
    fn keep(&mut self, name: &str, now: &Settings) {
        match name {
            "theme" => self.theme = now.theme,
            "font" => self.font.clone_from(&now.font),
            "font-size" => self.font_size = now.font_size,
            "sounds" => self.sounds = now.sounds,
            "updates" => self.updates = now.updates,
            "option" => self.option = now.option,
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
        writeln!(f, "font = {}", self.font)?;
        writeln!(f, "font-size = {}", self.font_size)?;
        writeln!(f, "sounds = {}", if self.sounds { "on" } else { "off" })?;
        writeln!(f, "updates = {}", self.updates.name())?;
        writeln!(f, "option = {}", option_name(self.option))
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

/// A line of the settings file not understood: its number, and why.
pub type Problem = (usize, String);

/// A problem as a compiler would tell it: the file, the line, why.
pub fn told(path: &Path, (line, problem): &Problem) -> String {
    format!("{}:{line}: {problem}", path.display())
}

/// What a settings file begins with when Moonship makes it.
const HEADER: &str = "# Moonship's settings. Each line is a name, =, and a value; # begins a\n# comment. A change applies as it is saved; `moonship settings` tells\n# what is wrong.\n";

/// Reads the settings file: None when there is none, which means the
/// defaults.
pub fn read(path: &Path, now: &Settings) -> Result<Option<(Settings, Vec<Problem>)>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(Settings::parse(&String::from_utf8_lossy(&bytes), now))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// The sizes of the Terminals' text, in points.
pub const FONT_SIZES: std::ops::RangeInclusive<f64> = 6.0..=72.0;

impl Settings {
    /// The Terminals' font, as these settings name it.
    pub fn terminal_font(&self) -> Result<macos::font::Font, String> {
        self.terminal_font_at(self.font_size)
    }

    /// The Terminals' font, as these settings name it, at `size` points.
    pub fn terminal_font_at(&self, size: f64) -> Result<macos::font::Font, String> {
        if self.font.eq_ignore_ascii_case(SYSTEM_FONT) {
            return macos::font::Font::monospaced(size);
        }
        macos::font::Font::named(&self.font, size)?.ok_or_else(|| format!("no font called {:?} on this Mac", self.font))
    }
}

/// How long the settings file must be still after a change to be read:
/// a save in place empties the file before it writes it.
const SETTLE: Duration = Duration::from_millis(50);

/// How long it is waited for at most: the folder watched may be a busy
/// one, the home folder itself while there is no `~/.config`, and never
/// still.
const SETTLE_AT_MOST: Duration = Duration::from_millis(500);

/// Watches the settings file, and its folder, which may come and go with
/// it, calling `changed` when the file has changed and been still for
/// `SETTLE`, or for `SETTLE_AT_MOST`. Returns only if it cannot watch.
pub fn watch(path: &Path, changed: impl Fn()) -> std::io::Result<()> {
    let mut events = [Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 }; 4];
    let mut watched = watching(path)?;
    let mut last = snapshot(path);
    loop {
        let Some((kqueue, _files)) = &watched else { return Ok(()) };
        kqueue.wait(&mut events, None)?;
        let until = std::time::Instant::now() + SETTLE_AT_MOST;
        while std::time::Instant::now() < until && kqueue.wait(&mut events, Some(SETTLE))? > 0 {}
        // Watched anew, the file being perhaps another now, before it is
        // read: no change goes unseen. Another file written in the folder
        // leaves the settings as they were, and wakes nobody.
        watched = watching(path)?;
        let now = snapshot(path);
        if now != last {
            last = now;
            changed();
        }
    }
}

/// What the settings file holds, or why it cannot be read.
fn snapshot(path: &Path) -> Result<Vec<u8>, std::io::ErrorKind> {
    std::fs::read(path).map_err(|e| e.kind())
}

/// A queue of the changes to the settings file, if it is there, and to the
/// nearest folder above it that is: what is watched is what was opened,
/// which a rename or a deletion leaves behind. None if nothing is there.
fn watching(path: &Path) -> std::io::Result<Option<(Kqueue, Vec<File>)>> {
    let open = |path: &Path| std::fs::OpenOptions::new().read(true).custom_flags(O_EVTONLY).open(path);
    let folder = path.ancestors().skip(1).find_map(|folder| open(folder).ok());
    let files: Vec<File> = open(path).ok().into_iter().chain(folder).collect();
    if files.is_empty() {
        return Ok(None);
    }
    let kqueue = Kqueue::new()?;
    for file in &files {
        let all = NOTE_DELETE | NOTE_WRITE | NOTE_EXTEND | NOTE_ATTRIB | NOTE_LINK | NOTE_RENAME | NOTE_REVOKE;
        kqueue.change(file.as_raw_fd() as usize, EVFILT_VNODE, EV_ADD | EV_CLEAR, all)?;
    }
    Ok(Some((kqueue, files)))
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
        eprintln!("{}", told(&path, problem));
    }
    Ok(problems.is_empty())
}

/// Writes one setting into the settings file as a person would: on the
/// last line that has it, its comment kept, or else on a new line at the
/// end; every other line as it was. Makes the file, and its folder, if
/// need be, and replaces it whole, renaming a new one over it in the
/// folder of the file a link points to, if it is one. Returns the new
/// text.
pub fn write_setting(path: &Path, name: &str, value: &str) -> Result<String, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => HEADER.to_owned(),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let named = |line: &str| line.split_once('#').map_or(line, |(line, _)| line).split_once('=').is_some_and(|(n, _)| n.trim() == name);
    let line = format!("{name} = {value}");
    match lines.iter().rposition(|l| named(l)) {
        Some(i) => {
            let old = &lines[i];
            let indent = &old[..old.len() - old.trim_start().len()];
            let comment = old.find('#').map_or("", |at| &old[old[..at].trim_end().len()..]);
            lines[i] = format!("{indent}{line}{comment}");
        }
        None => lines.push(line),
    }
    let mut text = lines.join("\n");
    text.push('\n');
    write_whole(path, &text)?;
    Ok(text)
}

/// Writes a file whole, as a new file renamed over it, so that nothing
/// ever reads it half written.
fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let folder = target.parent().ok_or_else(|| format!("{} has no folder", target.display()))?;
    std::fs::create_dir_all(folder).map_err(|e| format!("cannot make {}: {e}", folder.display()))?;
    let new = folder.join(format!(".settings.{}", std::process::id()));
    std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, &target)).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        format!("cannot write {}: {e}", target.display())
    })
}

/// Makes the settings file, if there is none, with every setting as it is
/// now, so that it shows them all.
pub fn make(path: &Path, settings: &Settings) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    write_whole(path, &format!("{HEADER}{settings}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    #[test]
    fn the_app_is_woken_only_when_the_settings_file_itself_changes() {
        let dir = std::env::temp_dir().join(format!("ms-settings-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config").join("settings");
        let calls = Arc::new(AtomicUsize::new(0));
        let (seen, watched) = (calls.clone(), path.clone());
        std::thread::spawn(move || watch(&watched, move || _ = seen.fetch_add(1, Ordering::SeqCst)));
        // How many times it has been woken in all, once it has been `n`
        // times or two seconds have gone by, and then a while longer.
        let woken = |n: usize| {
            let deadline = Instant::now() + Duration::from_secs(2);
            while calls.load(Ordering::SeqCst) < n && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_millis(300));
            calls.load(Ordering::SeqCst)
        };
        std::thread::sleep(Duration::from_millis(300));
        // With no settings file yet, a file written in the folder watched
        // for it wakes nothing.
        std::fs::write(dir.join("restore"), "layout").unwrap();
        assert_eq!(woken(0), 0);
        // The file made wakes it once; a file written beside it, or the
        // same bytes written again, nothing.
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme = light\n").unwrap();
        assert_eq!(woken(1), 1);
        std::fs::write(path.with_file_name("other"), "noise").unwrap();
        assert_eq!(woken(1), 1);
        std::fs::write(&path, "theme = light\n").unwrap();
        assert_eq!(woken(1), 1);
        // Changed, or taken away, it wakes it again.
        std::fs::write(&path, "theme = oled\n").unwrap();
        assert_eq!(woken(2), 2);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(woken(3), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_settings_file_made_in_a_folder_that_is_never_still_is_seen() {
        let dir = std::env::temp_dir().join(format!("ms-settings-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config").join("settings");
        let calls = Arc::new(AtomicUsize::new(0));
        let (seen, watched) = (calls.clone(), path.clone());
        std::thread::spawn(move || watch(&watched, move || _ = seen.fetch_add(1, Ordering::SeqCst)));
        std::thread::sleep(Duration::from_millis(300));
        // The folder watched while there is no settings file, a home folder
        // perhaps, has a file made and taken away in it every 10 ms.
        let busy = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (going, noise) = (busy.clone(), dir.join("noise"));
        let churn = std::thread::spawn(move || {
            while going.load(Ordering::SeqCst) {
                std::fs::write(&noise, "x").unwrap();
                std::fs::remove_file(&noise).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme = light\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while calls.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        busy.store(false, Ordering::SeqCst);
        churn.join().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1, "the settings file was never seen");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
