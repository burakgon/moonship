//! One simulator or emulator, as everybody is told of it.
use crate::chat::js::J;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum System {
    Ios,
    Android,
}

impl System {
    pub fn word(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
        }
    }

    pub fn read(word: &str) -> Option<Self> {
        [Self::Ios, Self::Android].into_iter().find(|one| one.word() == word)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    On,
    Starting,
    Stopping,
    Off,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Starting => "starting",
            Self::Stopping => "stopping",
            Self::Off => "off",
        }
    }

    /// Whether there is a screen to look at, or soon will be.
    pub fn runs(self) -> bool {
        matches!(self, Self::On | Self::Starting)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Phone,
    Foldable,
    Tablet,
    Watch,
    Other,
}

impl Form {
    pub fn word(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Foldable => "foldable",
            Self::Tablet => "tablet",
            Self::Watch => "watch",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// A simulator's own number, or `avd:` and the name of an emulator.
    pub id: String,
    pub system: System,
    pub form: Form,
    pub name: String,
    /// "iPhone 17", "Pixel 9".
    pub model: String,
    /// "iOS 27.2", "Android 17".
    pub version: String,
    pub state: State,
    /// By which adb knows a running emulator, as `emulator-5554`.
    pub serial: Option<String>,
    /// When it was last used, in seconds since 1970; 0 for never.
    pub last: u64,
    /// Its screen in pixels, upright, and how many of them are a point.
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    /// Why it cannot be started, where it cannot.
    pub broken: Option<String>,
    /// The Terminals whose agents use it now.
    pub users: Vec<u32>,
    /// How far a foldable is open, in degrees, as far as that is known.
    pub hinge: Option<u32>,
    /// Why it can be looked at and not touched, where that is so.
    pub deaf: Option<String>,
}

impl Device {
    pub fn json(&self) -> J {
        let users: Vec<J> = self.users.iter().map(|&id| J::Num(id.into())).collect();
        let mut told = J::obj()
            .with("id", self.id.as_str())
            .with("system", self.system.word())
            .with("form", self.form.word())
            .with("name", self.name.as_str())
            .with("model", self.model.as_str())
            .with("version", self.version.as_str())
            .with("state", self.state.word())
            .with("last", self.last)
            .with("width", u64::from(self.width))
            .with("height", u64::from(self.height))
            .with("scale", self.scale)
            .with("users", J::Arr(users));
        if let Some(serial) = &self.serial {
            told.set("serial", serial.as_str());
        }
        if let Some(why) = &self.broken {
            told.set("broken", why.as_str());
        }
        if let Some(degrees) = self.hinge {
            told.set("hinge", u64::from(degrees));
        }
        if let Some(why) = &self.deaf {
            told.set("deaf", why.as_str());
        }
        told
    }

    pub fn read(told: &J) -> Option<Self> {
        let word = |key: &str| told.str(key).unwrap_or_default().to_owned();
        let number = |key: &str| told.num(key).unwrap_or(0.).max(0.);
        let state = match told.str("state") {
            Some("on") => State::On,
            Some("starting") => State::Starting,
            Some("stopping") => State::Stopping,
            _ => State::Off,
        };
        let form = [Form::Phone, Form::Foldable, Form::Tablet, Form::Watch].into_iter().find(|form| told.str("form") == Some(form.word()));
        Some(Self {
            id: told.str("id")?.to_owned(),
            system: System::read(told.str("system")?)?,
            form: form.unwrap_or(Form::Other),
            name: word("name"),
            model: word("model"),
            version: word("version"),
            state,
            serial: told.str("serial").map(str::to_owned),
            last: number("last") as u64,
            width: number("width") as u32,
            height: number("height") as u32,
            scale: told.num("scale").filter(|&n| n > 0.).unwrap_or(1.),
            broken: told.str("broken").map(str::to_owned),
            users: told.arr("users").iter().filter_map(|id| if let J::Num(id) = id { Some(*id as u32) } else { None }).collect(),
            hinge: told.num("hinge").map(|degrees| degrees as u32),
            deaf: told.str("deaf").map(str::to_owned),
        })
    }

    /// Whether `word` names it, as a person or an agent would: its name, its
    /// model, its number or the start of it, or adb's name for it.
    pub fn is(&self, word: &str) -> bool {
        let word = word.trim();
        let same = |other: &str| other.eq_ignore_ascii_case(word) || other.to_lowercase() == word.to_lowercase();
        same(&self.name)
            || self.serial.as_deref().is_some_and(same)
            || same(&self.id)
            || self.id.strip_prefix("avd:").is_some_and(same)
            || word.len() >= 6 && self.system == System::Ios && self.id.to_lowercase().starts_with(&word.to_lowercase())
    }
}

/// Those that `word` names, the likeliest first: what runs, then what was used
/// last.
fn called<'a>(devices: &'a [Device], word: &str) -> Vec<&'a Device> {
    let mut found: Vec<&Device> = devices.iter().filter(|one| one.is(word)).collect();
    if found.is_empty() {
        found = devices.iter().filter(|one| one.model.eq_ignore_ascii_case(word)).collect();
    }
    found.sort_by_key(|one| (one.state, std::cmp::Reverse(one.last)));
    found
}

fn unknown(word: &str) -> String {
    format!("No device is called “{word}”. `moonship device list` shows them all.")
}

/// Why nobody chooses among `found`, and what tells them apart.
fn alike(word: &str, found: &[&Device]) -> String {
    let all: Vec<String> = found.iter().map(|one| format!("{} ({}, {})", one.id, one.model, one.state.word())).collect();
    format!("Several are called “{word}”: {}. Say which one by its id.", all.join(", "))
}

/// As `find`, for what cannot be taken back: of several with one name it is
/// none.
pub fn only<'a>(devices: &'a [Device], word: &str) -> Result<&'a Device, String> {
    match called(devices, word).as_slice() {
        [] => Err(unknown(word)),
        [one] => Ok(one),
        several => Err(alike(word, several)),
    }
}

/// Of `devices` the one that `word` names; of several with one name, the one
/// that runs, and then the one used last. Without a word, the one that runs,
/// where it is only one. Else why there is none.
pub fn find<'a>(devices: &'a [Device], word: Option<&str>) -> Result<&'a Device, String> {
    let known = |all: &[&Device]| all.iter().map(|one| format!("{} ({})", one.name, one.version)).collect::<Vec<_>>().join(", ");
    match word {
        Some(word) => match called(devices, word).as_slice() {
            [] => Err(unknown(word)),
            several @ [one, other, ..] if one.state.runs() && other.state.runs() => Err(alike(word, several)),
            [one, ..] => Ok(one),
        },
        None => {
            let running: Vec<&Device> = devices.iter().filter(|one| one.state.runs()).collect();
            match running.as_slice() {
                [] => Err("No simulator or emulator runs. `moonship device list` shows them, `moonship device start NAME` starts one.".into()),
                [one] => Ok(one),
                several => Err(format!("Several devices run: {}. Say which one with --on NAME.", known(several))),
            }
        }
    }
}

/// Where a place in the upright picture lies in the display as it is built
/// in, both from 0 to 1. `quarter` says so many quarters clockwise the device
/// is turned.
pub fn raw(x: f64, y: f64, quarter: u32) -> (f64, f64) {
    match quarter % 4 {
        1 => (y, 1. - x),
        2 => (1. - x, 1. - y),
        3 => (1. - y, x),
        _ => (x, y),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn device(id: &str, name: &str, state: State) -> Device {
        Device {
            id: id.into(),
            system: if id.starts_with("avd:") { System::Android } else { System::Ios },
            form: Form::Phone,
            name: name.into(),
            model: "iPhone 17".into(),
            version: "iOS 27.2".into(),
            state,
            serial: None,
            last: 0,
            width: 1206,
            height: 2622,
            scale: 3.,
            broken: None,
            users: Vec::new(),
            hinge: None,
            deaf: None,
        }
    }

    #[test]
    fn a_device_is_told_and_read_as_it_is() {
        let mut one = device("avd:Pixel_9", "Pixel 9", State::Starting);
        one.serial = Some("emulator-5554".into());
        (one.hinge, one.users) = (Some(130), vec![7, 76]);
        assert_eq!(Device::read(&J::parse(&one.json().text()).unwrap()), Some(one));
        assert_eq!(Device::read(&J::obj().with("id", "x")), None);
    }

    #[test]
    fn a_device_is_found_by_any_name_it_goes_by_and_the_running_one_without() {
        let mut pixel = device("avd:Pixel_9", "Pixel 9", State::Off);
        pixel.serial = Some("emulator-5554".into());
        let all = [device("658C7E8E-E541", "Work", State::Off), device("11112222-E541", "Work", State::On), pixel];
        let id = |word: Option<&str>| find(&all, word).map(|one| one.id.clone());
        assert_eq!(id(Some("work")).unwrap(), "11112222-E541", "the one that runs");
        assert_eq!(id(Some("658c7e8e")).unwrap(), "658C7E8E-E541");
        assert_eq!(id(Some("emulator-5554")).unwrap(), "avd:Pixel_9");
        assert_eq!(id(Some("pixel_9")).unwrap(), "avd:Pixel_9");
        assert_eq!(id(None).unwrap(), "11112222-E541");
        assert!(id(Some("Galaxy")).is_err());
        assert!(find(&all[..1], None).unwrap_err().contains("No simulator"));
        // What cannot be taken back is done to neither of two alike, and a
        // finger goes to neither where both run.
        let only = |word: &str| only(&all, word).map(|one| one.id.clone());
        assert_eq!(only("pixel 9").unwrap(), "avd:Pixel_9");
        assert!(only("Work").unwrap_err().contains("658C7E8E-E541 (iPhone 17, off)"));
        let both = [device("658C7E8E-E541", "Work", State::On), device("11112222-E541", "Work", State::On)];
        assert!(find(&both, Some("Work")).unwrap_err().contains("by its id"));
        assert!(find(&both, Some("11112222")).is_ok());
    }
}
