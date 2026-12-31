//! Makes an emulator as Android Studio does: by its files. Google's own tool
//! for it wants a Java that many computers do not have.
use super::super::device::Form;
use super::sdk::{self, Sdk};
use crate::chat::js::J;
use std::fmt::Write as _;
use std::path::PathBuf;

/// A device as Google's own list has it.
pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    pub form: Form,
    /// Its screen, as it lies in the device, and pixels in an inch.
    width: u32,
    height: u32,
    density: u32,
    /// The one outside of a foldable.
    outer: Option<(u32, u32)>,
    /// The first system it runs with.
    least: u32,
}

const fn phone(id: &'static str, name: &'static str, width: u32, height: u32, density: u32, least: u32) -> Kind {
    Kind { id, name, form: Form::Phone, width, height, density, outer: None, least }
}

const fn tablet(id: &'static str, name: &'static str, width: u32, height: u32) -> Kind {
    Kind { id, name, form: Form::Tablet, width, height, density: 320, outer: None, least: 30 }
}

const fn fold(id: &'static str, name: &'static str, inner: (u32, u32), density: u32, outer: (u32, u32), least: u32) -> Kind {
    Kind { id, name, form: Form::Foldable, width: inner.0, height: inner.1, density, outer: Some(outer), least }
}

/// The newest first, and those that stand for many before them.
const KINDS: [Kind; 34] = [
    phone("medium_phone", "Medium Phone", 1080, 2400, 420, 24),
    phone("small_phone", "Small Phone", 720, 1280, 320, 24),
    phone("pixel_10", "Pixel 10", 1080, 2424, 420, 36),
    phone("pixel_10a", "Pixel 10a", 1080, 2424, 420, 36),
    phone("pixel_10_pro", "Pixel 10 Pro", 1280, 2856, 480, 36),
    phone("pixel_10_pro_xl", "Pixel 10 Pro XL", 1344, 2992, 480, 36),
    fold("pixel_10_pro_fold", "Pixel 10 Pro Fold", (2076, 2152), 390, (1080, 2364), 36),
    phone("pixel_9", "Pixel 9", 1080, 2424, 420, 34),
    phone("pixel_9a", "Pixel 9a", 1080, 2424, 420, 35),
    phone("pixel_9_pro", "Pixel 9 Pro", 1280, 2856, 480, 34),
    phone("pixel_9_pro_xl", "Pixel 9 Pro XL", 1344, 2992, 480, 34),
    fold("pixel_9_pro_fold", "Pixel 9 Pro Fold", (2076, 2152), 390, (1080, 2424), 35),
    phone("pixel_8", "Pixel 8", 1080, 2400, 420, 34),
    phone("pixel_8a", "Pixel 8a", 1080, 2400, 420, 34),
    phone("pixel_8_pro", "Pixel 8 Pro", 1344, 2992, 480, 34),
    fold("pixel_fold", "Pixel Fold", (2208, 1840), 420, (1080, 2092), 34),
    phone("pixel_7", "Pixel 7", 1080, 2400, 420, 33),
    phone("pixel_7a", "Pixel 7a", 1080, 2400, 420, 33),
    phone("pixel_7_pro", "Pixel 7 Pro", 1440, 3120, 560, 33),
    phone("pixel_6", "Pixel 6", 1080, 2400, 420, 31),
    phone("pixel_6a", "Pixel 6a", 1080, 2400, 420, 32),
    phone("pixel_6_pro", "Pixel 6 Pro", 1440, 3120, 560, 31),
    phone("pixel_5", "Pixel 5", 1080, 2340, 440, 30),
    phone("pixel_4", "Pixel 4", 1080, 2280, 440, 29),
    phone("pixel_4_xl", "Pixel 4 XL", 1440, 3040, 560, 29),
    phone("pixel_4a", "Pixel 4a", 1080, 2340, 440, 30),
    phone("pixel_3a", "Pixel 3a", 1080, 2220, 440, 28),
    phone("pixel_3", "Pixel 3", 1080, 2160, 440, 28),
    phone("pixel_2", "Pixel 2", 1080, 1920, 420, 26),
    phone("pixel", "Pixel", 1080, 1920, 420, 25),
    tablet("medium_tablet", "Medium Tablet", 2560, 1600),
    tablet("pixel_tablet", "Pixel Tablet", 2560, 1600),
    tablet("small_tablet", "Small Tablet", 1920, 1200),
    tablet("pixel_c", "Pixel C", 2560, 1800),
];

pub fn kind(id: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.id == id)
}

/// A system that is installed: its folder within the SDK, and what it is.
struct Image {
    path: String,
    api: u32,
    target: String,
    tag: String,
    tag_name: String,
    abi: String,
}

impl Image {
    fn name(&self) -> String {
        let more = match self.tag.as_str() {
            "default" => "",
            "google_apis" => " with Google APIs",
            "google_apis_playstore" => " with Google Play",
            _ => return format!("{} {}", sdk::version(&self.target), self.tag_name),
        };
        format!("{}{more}", sdk::version(&self.target))
    }
}

fn images(sdk: &Sdk) -> Vec<Image> {
    let folders = |path: PathBuf| std::fs::read_dir(path).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect::<Vec<_>>();
    // Only its own kind of chip is quick enough to be of use.
    let own = if cfg!(target_arch = "aarch64") { "arm64-v8a" } else { "x86_64" };
    let root = sdk.root.join("system-images");
    let mut found = Vec::new();
    for target in folders(root.clone()) {
        for tag in folders(root.join(&target)) {
            let place = root.join(&target).join(&tag).join(own);
            let told = sdk::read(&place.join("source.properties"));
            // Television, car and glasses have no screen to be held in a hand.
            if told.is_empty() || ["tv", "automotive", "xr", "desktop", "glasses"].iter().any(|other| tag.contains(other)) {
                continue;
            }
            let api = told.get("AndroidVersion.ApiLevel").and_then(|api| api.split('.').next()?.parse().ok()).unwrap_or(0);
            let tag_name = told.get("SystemImage.TagDisplay").cloned().unwrap_or_else(|| tag.clone());
            found.push(Image { path: format!("system-images/{target}/{tag}/{own}/"), api, target: target.clone(), tag, tag_name, abi: own.into() });
        }
    }
    // The newest first, and that with Google's own services before the plain.
    found.sort_by(|a, b| (b.api, b.tag.starts_with("google"), &a.path).cmp(&(a.api, a.tag.starts_with("google"), &b.path)));
    found
}

/// The systems that are installed here, each with the devices it runs on.
pub fn kinds(sdk: &Sdk) -> J {
    let systems = images(sdk).into_iter().filter(|image| !image.tag.contains("wear")).map(|image| {
        let kinds: Vec<J> = KINDS.iter().filter(|kind| image.api >= kind.least).map(|kind| J::obj().with("id", kind.id).with("name", kind.name).with("family", kind.form.word())).collect();
        J::obj().with("id", image.path.as_str()).with("name", image.name()).with("kinds", J::Arr(kinds))
    });
    J::Arr(systems.collect())
}

/// Makes one, and says its number.
pub fn create(sdk: &Sdk, name: &str, kind_id: &str, system: Option<&str>) -> Result<String, String> {
    let kind = kind(kind_id).ok_or_else(|| format!("There is no kind of device “{kind_id}”."))?;
    let images = images(sdk);
    let image = match system {
        Some(path) => images.iter().find(|image| image.path.trim_end_matches('/') == path.trim_end_matches('/')).ok_or("That system is not installed.")?,
        None => images.iter().find(|image| image.api >= kind.least && !image.tag.contains("wear")).ok_or("No system image is installed that it runs with. Android Studio’s SDK Manager has them, under SDK Platforms.")?,
    };
    let shown = name.trim();
    if shown.is_empty() || shown.contains(['\n', '\r']) {
        return Err("It needs a name.".into());
    }
    let mut id: String = shown.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).collect();
    if !id.chars().any(|c| c.is_ascii_alphanumeric()) {
        id = kind.id.into();
    }
    let first = id.clone();
    let mut again = 1;
    while sdk.avds.join(format!("{id}.ini")).exists() || sdk.avds.join(format!("{id}.avd")).exists() {
        again += 1;
        id = format!("{first}_{again}");
    }
    let folder = sdk.avds.join(format!("{id}.avd"));
    let written = |path: PathBuf, text: String| std::fs::write(&path, text).map_err(|why| format!("{} cannot be written: {why}", path.display()));
    std::fs::create_dir_all(&folder).map_err(|why| format!("{} cannot be made: {why}", folder.display()))?;
    let made = written(folder.join("config.ini"), config(kind, image, &id, shown))
        .and_then(|()| written(sdk.avds.join(format!("{id}.ini")), format!("avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/{id}.avd\ntarget={}\n", folder.display(), image.target)));
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&folder);
    }
    made.map(|()| format!("avd:{id}"))
}

fn config(kind: &Kind, image: &Image, id: &str, name: &str) -> String {
    let play = image.tag.contains("playstore");
    let cores = std::thread::available_parallelism().map_or(4, |all| (all.get() / 2).clamp(2, 4));
    let mut out = format!(
        "AvdId={id}
PlayStore.enabled={play}
abi.type={abi}
avd.ini.displayname={name}
avd.ini.encoding=UTF-8
disk.dataPartition.size=6G
fastboot.forceColdBoot=no
fastboot.forceFastBoot=yes
hw.accelerometer=yes
hw.arc=false
hw.audioInput=yes
hw.battery=yes
hw.camera.back=virtualscene
hw.camera.front=emulated
hw.cpu.arch={arch}
hw.cpu.ncore={cores}
hw.dPad=no
hw.device.manufacturer=Google
hw.device.name={device}
hw.gps=yes
hw.gpu.enabled=yes
hw.gpu.mode=auto
hw.gyroscope=yes
hw.initialOrientation={held}
hw.keyboard=yes
hw.lcd.density={density}
hw.lcd.height={height}
hw.lcd.width={width}
hw.mainKeys=no
hw.ramSize=2048
hw.sdCard=yes
hw.sensors.orientation=yes
hw.sensors.proximity=yes
hw.trackBall=no
image.sysdir.1={path}
runtime.network.latency=none
runtime.network.speed=full
sdcard.size=512M
showDeviceFrame=no
tag.display={tag_name}
tag.id={tag}
target={target}
vm.heapSize=256
",
        abi = image.abi,
        arch = if image.abi.starts_with("arm64") { "arm64" } else { "x86_64" },
        device = kind.id,
        held = if kind.width > kind.height { "landscape" } else { "portrait" },
        density = kind.density,
        height = kind.height,
        width = kind.width,
        path = image.path,
        tag = image.tag,
        tag_name = image.tag_name,
        target = image.target,
    );
    if let Some((width, height)) = kind.outer {
        // How it folds, as Google's list has all of theirs: like a book, with
        // a screen of its own outside.
        let _ = write!(
            out,
            "hw.displayRegion.0.1.height={height}
hw.displayRegion.0.1.width={width}
hw.displayRegion.0.1.xOffset=0
hw.displayRegion.0.1.yOffset=0
hw.sensor.hinge=yes
hw.sensor.hinge.areas={middle}-0-0-{tall}
hw.sensor.hinge.count=1
hw.sensor.hinge.defaults=180
hw.sensor.hinge.fold_to_displayRegion.0.1_at_posture=1
hw.sensor.hinge.ranges=0-180
hw.sensor.hinge.sub_type=1
hw.sensor.hinge.type=1
hw.sensor.hinge_angles_posture_definitions=0-30, 30-150, 150-180
hw.sensor.posture_list=1, 2, 3
",
            middle = kind.width / 2,
            tall = kind.height,
        );
    }
    out
}

/// Gives it another name to be shown by. Its number stays.
pub fn rename(sdk: &Sdk, id: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['\n', '\r']) {
        return Err("It needs a name.".into());
    }
    let path = sdk.folder(id).ok_or("Its files are gone.")?.join("config.ini");
    let old = std::fs::read_to_string(&path).map_err(|why| format!("{} cannot be read: {why}", path.display()))?;
    let mut lines: Vec<String> = old.lines().filter(|line| line.split('=').next().map(str::trim) != Some("avd.ini.displayname")).map(str::to_owned).collect();
    lines.push(format!("avd.ini.displayname={name}"));
    std::fs::write(&path, lines.join("\n") + "\n").map_err(|why| format!("{} cannot be written: {why}", path.display()))
}

/// Takes away what its apps and its system have written, as Android Studio's
/// Wipe Data does: it begins as new.
pub fn erase(sdk: &Sdk, id: &str) -> Result<(), String> {
    let folder = sdk.folder(id).ok_or("Its files are gone.")?;
    for name in ["userdata-qemu.img", "userdata-qemu.img.qcow2", "cache.img", "cache.img.qcow2", "encryptionkey.img", "encryptionkey.img.qcow2", "sdcard.img", "sdcard.img.qcow2"] {
        gone(std::fs::remove_file(folder.join(name)))?;
    }
    gone(std::fs::remove_dir_all(folder.join("snapshots")))
}

pub fn delete(sdk: &Sdk, id: &str) -> Result<(), String> {
    // Only what is an emulator's own folder, whatever its file says.
    if let Some(folder) = sdk.folder(id) {
        if folder.extension().is_none_or(|end| end != "avd") {
            return Err(format!("{} is not an emulator’s own folder. Take it away yourself.", folder.display()));
        }
        gone(std::fs::remove_dir_all(&folder))?;
    }
    gone(std::fs::remove_file(sdk.avds.join(format!("{id}.ini"))))
}

fn gone(done: std::io::Result<()>) -> Result<(), String> {
    match done {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(format!("Its files cannot be taken away: {why}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::device::State;
    use super::*;

    #[test]
    fn an_emulator_is_made_renamed_erased_and_taken_away_by_its_files() {
        let folder = std::env::temp_dir().join(format!("ms-devices-create-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let sdk = Sdk { root: folder.join("sdk"), avds: folder.join("avd") };
        assert!(create(&sdk, "Mine", "pixel_9", None).unwrap_err().contains("SDK Manager"));
        let own = if cfg!(target_arch = "aarch64") { "arm64-v8a" } else { "x86_64" };
        for (target, api) in [("android-34", "34"), ("android-37.0", "37.0")] {
            let image = sdk.root.join("system-images").join(target).join("google_apis").join(own);
            std::fs::create_dir_all(&image).unwrap();
            std::fs::write(image.join("source.properties"), format!("AndroidVersion.ApiLevel={api}\nSystemImage.TagDisplay=Google APIs\n")).unwrap();
        }
        let kinds = kinds(&sdk);
        let names: Vec<_> = kinds.as_arr().iter().map(|one| (one.str("name").unwrap(), one.arr("kinds").iter().any(|kind| kind.str("id") == Some("pixel_10")))).collect();
        assert_eq!(names, [("Android 17 with Google APIs", true), ("Android 14 with Google APIs", false)]);
        let id = create(&sdk, "Ayşe’s Pixel", "pixel_9_pro_fold", None).unwrap();
        assert_eq!(id, "avd:Ay_e_s_Pixel");
        assert_eq!(create(&sdk, "Ayşe’s Pixel", "pixel_9", None).unwrap(), "avd:Ay_e_s_Pixel_2", "beside the one that has its name");
        let find = || sdk.devices(&[]).into_iter().find(|one| one.id == id).unwrap();
        let one = find();
        assert_eq!((one.name.as_str(), one.model.as_str(), one.version.as_str(), one.form, one.state, one.broken), ("Ayşe’s Pixel", "Pixel 9 Pro Fold", "Android 17", Form::Foldable, State::Off, None));
        rename(&sdk, "Ay_e_s_Pixel", "Fold").unwrap();
        assert_eq!(find().name, "Fold");
        let own = sdk.folder("Ay_e_s_Pixel").unwrap();
        std::fs::write(own.join("userdata-qemu.img"), "old").unwrap();
        std::fs::create_dir_all(own.join("snapshots/default_boot")).unwrap();
        erase(&sdk, "Ay_e_s_Pixel").unwrap();
        assert!(!own.join("userdata-qemu.img").exists() && !own.join("snapshots").exists() && own.join("config.ini").exists());
        delete(&sdk, "Ay_e_s_Pixel").unwrap();
        assert!(!own.exists() && sdk.devices(&[]).len() == 1);
        // One whose file points somewhere else takes nothing away there.
        let other = folder.join("work");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(sdk.avds.join("odd.ini"), format!("path={}\n", other.display())).unwrap();
        assert!(delete(&sdk, "odd").is_err() && other.exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
