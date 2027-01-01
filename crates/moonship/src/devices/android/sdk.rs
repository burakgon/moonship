//! Where Google's tools and emulators lie on this computer, and what each of
//! those files says.
use super::super::device::{Device, Form, State, System};
use super::create;
use super::emulator::Found;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sdk {
    pub root: PathBuf,
    /// The folder of the emulators' own files.
    pub avds: PathBuf,
}

/// A variable that Google's tools go by, as a Terminal has it.
fn told(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).or_else(|| crate::agents::environment::shell().ok()?.exports(name)).map(PathBuf::from).filter(|path| path.is_absolute())
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

impl Sdk {
    pub fn find() -> Option<Self> {
        let named = ["ANDROID_HOME", "ANDROID_SDK_ROOT"].into_iter().filter_map(told);
        let usual = [home().join("Library/Android/sdk"), home().join("Android/Sdk"), "/opt/android-sdk".into(), "/usr/lib/android-sdk".into(), "/opt/homebrew/share/android-commandlinetools".into()];
        let root = named.chain(usual).find(|root| root.join("emulator/emulator").is_file())?;
        let within = |folder: PathBuf| folder.join("avd");
        let avds = told("ANDROID_AVD_HOME").or_else(|| told("ANDROID_USER_HOME").map(within)).or_else(|| told("ANDROID_EMULATOR_HOME").map(within)).unwrap_or_else(|| home().join(".android/avd"));
        Some(Self { root, avds })
    }

    pub fn emulator(&self) -> PathBuf {
        self.root.join("emulator/emulator")
    }

    pub fn adb(&self) -> PathBuf {
        let own = self.root.join("platform-tools/adb");
        if own.is_file() { own } else { crate::agents::program_path("adb").unwrap_or(own) }
    }

    /// Every emulator that was made here, with those of `running` as they are.
    pub fn devices(&self, running: &[Found]) -> Vec<Device> {
        let mut all: Vec<Device> = std::fs::read_dir(&self.avds)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = path.file_name()?.to_str()?.strip_suffix(".ini")?.to_owned();
                self.device(&name, &read(&path))
            })
            .collect();
        for one in running {
            match all.iter_mut().find(|device| device.id == one.id()) {
                Some(device) => one.runs_as(device),
                None => {
                    // Its files lie elsewhere: what it says of itself is enough.
                    let folder = one.folder.clone().unwrap_or_default();
                    let mut device = described(&one.name, &read(&folder.join("config.ini")), None);
                    device.broken = None;
                    one.runs_as(&mut device);
                    all.push(device);
                }
            }
        }
        all
    }

    /// The folder of one, as its own file says it.
    pub fn folder(&self, name: &str) -> Option<PathBuf> {
        let told = read(&self.avds.join(format!("{name}.ini")));
        let whole = told.get("path").map(PathBuf::from).filter(|path| path.is_dir());
        // One that was carried here from another computer.
        whole.or_else(|| told.get("path.rel").and_then(|path| Some(self.avds.parent()?.join(path)))).filter(|path| path.is_dir())
    }

    fn device(&self, name: &str, told: &HashMap<String, String>) -> Option<Device> {
        let Some(folder) = self.folder(name) else {
            let mut gone = described(name, told, None);
            gone.broken = Some("Its files are gone.".into());
            return Some(gone);
        };
        let config = read(&folder.join("config.ini"));
        let mut device = described(name, &config, told.get("target").map(String::as_str));
        let image = config.get("image.sysdir.1").map(|path| self.root.join(path.trim_end_matches('/')));
        if !image.is_some_and(|image| image.is_dir()) {
            device.broken = Some("Its system image is not installed any more.".into());
        }
        // The emulator writes its settings anew each time that it begins.
        let last = std::fs::metadata(folder.join("hardware-qemu.ini")).and_then(|file| file.modified()).ok();
        device.last = last.and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |since| since.as_secs());
        Some(device)
    }
}

/// `key=value` lines, with or without room around the sign.
pub fn read(path: &Path) -> HashMap<String, String> {
    let text = crate::sys::small_text(path, 1 << 18).unwrap_or_default();
    text.lines().filter_map(|line| line.split_once('=')).map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned())).collect()
}

/// "Android 17" of `android-37.0`.
pub fn version(target: &str) -> String {
    let api = target.rsplit("android-").next().unwrap_or_default();
    let number = |api: &str| api.split(['.', '-']).next().and_then(|first| first.parse::<u32>().ok());
    match number(api) {
        Some(api @ 33..) => format!("Android {}", api - 20),
        Some(32) => "Android 12L".into(),
        Some(31) => "Android 12".into(),
        Some(api @ 28..=30) => format!("Android {}", api - 19),
        Some(27) => "Android 8.1".into(),
        Some(26) => "Android 8.0".into(),
        Some(25) => "Android 7.1".into(),
        Some(24) => "Android 7.0".into(),
        Some(23) => "Android 6.0".into(),
        Some(api) => format!("Android API {api}"),
        // One that is not out yet has a name in place of a number.
        None if !api.is_empty() => format!("Android {api}"),
        None => "Android".into(),
    }
}

fn described(name: &str, config: &HashMap<String, String>, target: Option<&str>) -> Device {
    let word = |key: &str| config.get(key).map(String::as_str).filter(|value| !value.is_empty() && *value != "<build>");
    let number = |key: &str| word(key).and_then(|value| value.parse::<u32>().ok()).unwrap_or(0);
    let kind = word("hw.device.name").and_then(create::kind);
    let density = f64::from(number("hw.lcd.density"));
    let (width, height) = (number("hw.lcd.width"), number("hw.lcd.height"));
    let image = word("image.sysdir.1").unwrap_or_default();
    let watch = word("tag.id").is_some_and(|tag| tag.contains("wear"));
    let form = match kind {
        _ if watch => Form::Watch,
        Some(kind) => kind.form,
        None if word("hw.sensor.hinge") == Some("yes") => Form::Foldable,
        None if density > 0. && f64::from(width.min(height)) * 160. / density >= 600. => Form::Tablet,
        None => Form::Phone,
    };
    // An image's own folder says its system where the file beside does not.
    let system = target.or(word("target")).unwrap_or_else(|| image.split('/').find(|part| part.starts_with("android-")).unwrap_or_default());
    Device {
        id: format!("avd:{name}"),
        system: System::Android,
        form,
        name: word("avd.ini.displayname").map_or_else(|| name.replace('_', " "), str::to_owned),
        model: kind.map_or_else(|| word("hw.device.name").unwrap_or("Android device").replace('_', " "), |kind| kind.name.to_owned()),
        version: version(system),
        state: State::Off,
        serial: None,
        last: 0,
        width,
        height,
        scale: if density > 0. { density / 160. } else { 1. },
        broken: None,
        users: Vec::new(),
        hinge: None,
        deaf: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_emulator_is_told_as_its_files_say_and_one_without_its_system_cannot_begin() {
        let folder = std::env::temp_dir().join(format!("ms-devices-avds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let sdk = Sdk { root: folder.join("sdk"), avds: folder.join("avd") };
        std::fs::create_dir_all(sdk.root.join("system-images/android-36/google_apis/arm64-v8a")).unwrap();
        let made = |name: &str, config: &str| {
            let own = sdk.avds.join(format!("{name}.avd"));
            std::fs::create_dir_all(&own).unwrap();
            std::fs::write(own.join("config.ini"), config).unwrap();
            std::fs::write(sdk.avds.join(format!("{name}.ini")), format!("path={}\ntarget=android-36\n", own.display())).unwrap();
        };
        made("Pixel_9", "hw.device.name = pixel_9\nhw.lcd.width=1080\nhw.lcd.height=2424\nhw.lcd.density=420\nimage.sysdir.1=system-images/android-36/google_apis/arm64-v8a/\n");
        made("wide", "avd.ini.displayname=My Tablet\nhw.device.name=mine\nhw.lcd.width=1600\nhw.lcd.height=2560\nhw.lcd.density=320\nimage.sysdir.1=system-images/android-30/google_apis/arm64-v8a/\n");
        std::fs::write(sdk.avds.join("gone.ini"), "path=/nowhere/gone.avd\ntarget=android-30\n").unwrap();
        let mut all = sdk.devices(&[]);
        all.sort_by(|a, b| a.id.cmp(&b.id));
        let told: Vec<_> = all.iter().map(|one| (one.id.as_str(), one.name.as_str(), one.model.as_str(), one.version.as_str(), one.form, one.broken.is_some())).collect();
        assert_eq!(
            told,
            [
                ("avd:Pixel_9", "Pixel 9", "Pixel 9", "Android 16", Form::Phone, false),
                ("avd:gone", "gone", "Android device", "Android 11", Form::Phone, true),
                ("avd:wide", "My Tablet", "mine", "Android 16", Form::Tablet, true),
            ]
        );
        assert_eq!((all[0].width, all[0].height, all[0].scale), (1080, 2424, 2.625));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_system_goes_by_the_name_people_know_it_by() {
        let names = ["android-37.0", "android-33", "android-32", "android-29", "android-Baklava", "android-34-ext8", ""].map(version);
        assert_eq!(names, ["Android 17", "Android 13", "Android 12L", "Android 10", "Android Baklava", "Android 14", "Android"]);
    }
}
