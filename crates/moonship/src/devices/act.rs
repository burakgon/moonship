//! What can be asked of a device besides touching it, in the same words for
//! both systems.
use super::android::emulator::Link;
use super::android::sdk::Sdk;
use super::android::{create, emulator};
use super::device::{Device, State, System, raw};
use super::host::Host;
use super::{apple, tool};
use crate::chat::js::J;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const QUICK: Duration = Duration::from_secs(20);
const SLOW: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    Start,
    Stop,
    Restart,
    Erase,
    Delete,
    Rename(String),
    Create { name: String, kind: String, system: Option<String> },
    Open(String),
    Install(String),
    Uninstall(String),
    Launch { app: String, words: Vec<String> },
    End(String),
    Apps,
    /// Puts words where a paste takes them from.
    Paste(String),
    /// What was copied last.
    Copied,
    Location(Option<(f64, f64)>),
    /// Allowed, not allowed, or asked for again.
    Permission { app: String, what: String, allow: Option<bool> },
    Push { app: String, told: J },
    Media(String),
    Shake,
    /// A finger or a face that is known, or is not.
    Face(bool),
    Set { what: String, value: String },
    Settings,
    Memory,
    /// Whether the device's own keyboard shows on its screen.
    Keyboard(bool),
    /// Without a path its bytes are in the answer: for whoever asks from
    /// another computer.
    Picture { path: Option<String>, edge: u32, points: bool, jpeg: bool },
    Elements,
}

impl Asked {
    /// Of what a client says, where it is one of these.
    pub fn read(told: &J) -> Option<Result<Self, String>> {
        let word = |key: &str| told.str(key).filter(|word| !word.is_empty()).map(str::to_owned).ok_or_else(|| format!("“{key}” is missing."));
        let asked = match told.str("do")? {
            "start" => Ok(Self::Start),
            "stop" => Ok(Self::Stop),
            "restart" => Ok(Self::Restart),
            "erase" => Ok(Self::Erase),
            "delete" => Ok(Self::Delete),
            "rename" => word("name").map(Self::Rename),
            "create" => word("name").and_then(|name| Ok(Self::Create { name, kind: word("kind")?, system: told.str("system").map(str::to_owned) })),
            "open" => word("link").map(Self::Open),
            "install" => word("path").map(Self::Install),
            "uninstall" => word("app").map(Self::Uninstall),
            "launch" => word("app").map(|app| Self::Launch { app, words: told.arr("words").iter().filter_map(J::as_str).map(str::to_owned).collect() }),
            "end" => word("app").map(Self::End),
            "apps" => Ok(Self::Apps),
            "paste" => word("text").map(Self::Paste),
            "copied" => Ok(Self::Copied),
            "location" => match (told.num("north"), told.num("east")) {
                (Some(north), Some(east)) if (-90. ..=90.).contains(&north) && (-180. ..=180.).contains(&east) => Ok(Self::Location(Some((north, east)))),
                (None, None) => Ok(Self::Location(None)),
                _ => Err("A place is a latitude from -90 to 90 and a longitude from -180 to 180.".into()),
            },
            "permission" => word("app").and_then(|app| {
                let allow = match told.str("allow") {
                    Some("yes") => Some(true),
                    Some("no") => Some(false),
                    _ => None,
                };
                Ok(Self::Permission { app, what: word("what")?, allow })
            }),
            "push" => match told.get("told") {
                Some(what @ J::Obj(_)) => Ok(Self::Push { app: told.str("app").unwrap_or_default().to_owned(), told: what.clone() }),
                _ => Err("“told” is to be the notification, as JSON.".into()),
            },
            "media" => word("path").map(Self::Media),
            "shake" => Ok(Self::Shake),
            "face" => Ok(Self::Face(told.str("fits") != Some("no"))),
            "set" => word("what").and_then(|what| Ok(Self::Set { what, value: word("value")? })),
            "settings" => Ok(Self::Settings),
            "memory" => Ok(Self::Memory),
            "keyboard" => Ok(Self::Keyboard(told.flag("on"))),
            "picture" => {
                let path = if told.flag("bytes") { Ok(None) } else { word("path").map(Some) };
                path.map(|path| Self::Picture { path, edge: told.num("edge").unwrap_or(0.) as u32, points: told.flag("points"), jpeg: told.str("type") == Some("jpeg") })
            }
            "elements" => Ok(Self::Elements),
            _ => return None,
        };
        Some(asked)
    }

    /// Whether an emulator's channel has to be open for it.
    pub fn wants_link(&self) -> bool {
        matches!(self, Self::Paste(_) | Self::Copied | Self::Location(_) | Self::Face(_) | Self::Picture { .. } | Self::Elements)
    }

    /// Whether the list of devices is another one after it.
    pub fn changes(&self) -> bool {
        matches!(self, Self::Start | Self::Stop | Self::Restart | Self::Erase | Self::Delete | Self::Rename(_) | Self::Create { .. })
    }
}

/// What is there to do it with.
#[derive(Clone)]
pub struct With {
    pub developer: Option<PathBuf>,
    pub host: Option<Arc<Host>>,
    pub sdk: Option<Sdk>,
    pub link: Option<Arc<Link>>,
    /// Where the emulators' logs go.
    pub folder: PathBuf,
}

pub const NO_XCODE: &str = "Xcode is not installed on this Mac. Get it from the App Store, open it once and choose iOS.";
pub const NO_ANDROID: &str = "The Android SDK was not found on this computer. Install Android Studio, open it once and follow its setup.";

/// Does it, on a thread that has time.
pub fn act(with: &With, device: Option<&Device>, asked: &Asked) -> Result<J, String> {
    let system = match (device, asked) {
        (Some(device), _) => device.system,
        (None, Asked::Create { system, .. }) if system.as_deref().is_some_and(|system| system.starts_with("system-images")) => System::Android,
        (None, Asked::Create { kind, .. }) if !kind.starts_with("com.apple.") => System::Android,
        (None, Asked::Create { .. }) => System::Ios,
        _ => return Err("Which device?".into()),
    };
    if let Asked::Install(path) | Asked::Media(path) = asked
        && !std::path::Path::new(path).exists()
    {
        return Err(format!("There is nothing at {path}."));
    }
    if let Asked::Picture { path: None, edge, points, jpeg } = asked {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let kept = with.folder.join(format!("picture-{}", COUNT.fetch_add(1, Ordering::Relaxed)));
        let path = Some(kept.to_string_lossy().into_owned());
        let told = act(with, device, &Asked::Picture { path, edge: *edge, points: *points, jpeg: *jpeg });
        let bytes = std::fs::read(&kept);
        let _ = std::fs::remove_file(&kept);
        return Ok(told?.with("bytes", crate::hearing::base64(&bytes.map_err(|why| why.to_string())?)));
    }
    if system == System::Android {
        return android(with, device, asked);
    }
    let developer = with.developer.as_deref().ok_or(NO_XCODE)?;
    let host = || with.host.as_ref().ok_or_else(|| "This Moonship cannot reach the simulators.".to_owned());
    let to_host = |what: &str| J::obj().with("do", what).with("name", device.map_or("", |one| one.id.as_str()));
    match asked {
        Asked::Picture { path, edge, points, jpeg } => {
            let told = to_host("picture").with("path", path.as_deref().unwrap_or_default()).with("edge", u64::from(*edge)).with("points", *points).with("type", if *jpeg { "jpeg" } else { "png" });
            host()?.ask(told, QUICK)
        }
        Asked::Elements => host()?.ask(to_host("elements"), QUICK),
        Asked::Memory => host()?.ask(to_host("memory"), QUICK),
        // Its own keyboard is there where no other one is.
        Asked::Keyboard(on) => host()?.ask(to_host("keyboard").with("on", !on), QUICK),
        _ => apple::act(developer, device, asked),
    }
}

/// The sizes of text by Apple's names, and what they are to Android.
const SIZES: [(&str, f64); 12] = [
    ("extra-small", 0.85),
    ("small", 0.85),
    ("medium", 1.),
    ("large", 1.),
    ("extra-large", 1.15),
    ("extra-extra-large", 1.3),
    ("extra-extra-extra-large", 1.5),
    ("accessibility-medium", 1.6),
    ("accessibility-large", 1.7),
    ("accessibility-extra-large", 1.8),
    ("accessibility-extra-extra-large", 1.9),
    ("accessibility-extra-extra-extra-large", 2.),
];

/// What an app may be allowed, by one word.
const PERMISSIONS: [(&str, &[&str]); 12] = [
    ("camera", &["CAMERA"]),
    ("microphone", &["RECORD_AUDIO"]),
    ("location", &["ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION"]),
    ("location-always", &["ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION", "ACCESS_BACKGROUND_LOCATION"]),
    ("contacts", &["READ_CONTACTS", "WRITE_CONTACTS"]),
    ("calendar", &["READ_CALENDAR", "WRITE_CALENDAR"]),
    ("photos", &["READ_MEDIA_IMAGES", "READ_MEDIA_VIDEO"]),
    ("notifications", &["POST_NOTIFICATIONS"]),
    ("phone", &["CALL_PHONE", "READ_PHONE_STATE"]),
    ("sms", &["SEND_SMS", "READ_SMS", "RECEIVE_SMS"]),
    ("bluetooth", &["BLUETOOTH_CONNECT", "BLUETOOTH_SCAN"]),
    ("motion", &["ACTIVITY_RECOGNITION"]),
];

struct Adb {
    program: PathBuf,
    serial: String,
}

impl Adb {
    fn run(&self, words: &[&str], input: Option<&[u8]>, within: Duration) -> Result<String, String> {
        let ran = tool::run(Command::new(&self.program).args(["-s", &self.serial]).args(words), input, within)?;
        let said = if ran.err.trim().is_empty() { ran.text() } else { ran.err.trim().to_owned() };
        if ran.fine { Ok(ran.text()) } else { Err(plainly(&said)) }
    }

    /// One line for the device's own shell.
    fn shell(&self, line: &str) -> Result<String, String> {
        self.run(&["shell", line], None, QUICK)
    }
}

/// What adb says went wrong, without its own name before it.
fn plainly(said: &str) -> String {
    let line = said.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or("Android refused.");
    let line = line.strip_prefix("adb: ").or_else(|| line.strip_prefix("error: ")).unwrap_or(line);
    if line.contains("device offline") || line.contains("not found") && line.contains("device") { "Android is not up yet.".into() } else { line.to_owned() }
}

/// In single quotes, as the device's shell has them.
fn quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

fn android(with: &With, device: Option<&Device>, asked: &Asked) -> Result<J, String> {
    let sdk = with.sdk.as_ref().ok_or(NO_ANDROID)?;
    if let Asked::Create { name, kind, system } = asked {
        return create::create(sdk, name, kind, system.as_deref()).map(|id| J::obj().with("id", id));
    }
    let device = device.ok_or("Which device?")?;
    let name = device.id.strip_prefix("avd:").unwrap_or(&device.id);
    let fine = |_: String| J::obj();
    let done = |()| J::obj();
    let off = || if device.state == State::Off { Ok(()) } else { Err(format!("{} runs. Stop it first.", device.name)) };
    match asked {
        Asked::Start if device.state.runs() => return Ok(J::obj()),
        Asked::Start => return begin(sdk, name, with),
        Asked::Rename(to) => return create::rename(sdk, name, to).map(done),
        Asked::Delete | Asked::Erase | Asked::Restart if device.state != State::Off => {
            stop(sdk, device, with)?;
            return match asked {
                Asked::Delete => create::delete(sdk, name).map(done),
                Asked::Erase => create::erase(sdk, name).and_then(|()| begin(sdk, name, with)),
                _ => begin(sdk, name, with),
            };
        }
        Asked::Delete => return off().and_then(|()| create::delete(sdk, name)).map(done),
        Asked::Erase => return off().and_then(|()| create::erase(sdk, name)).map(done),
        Asked::Restart => return begin(sdk, name, with),
        Asked::Stop if device.state == State::Off => return Ok(J::obj()),
        Asked::Stop => return stop(sdk, device, with),
        _ => {}
    }
    let serial = device.serial.clone().ok_or_else(|| format!("{} is off.", device.name))?;
    let adb = Adb { program: sdk.adb(), serial };
    let link = || with.link.as_ref().ok_or_else(|| "The emulator does not let itself be reached.".to_owned());
    match asked {
        Asked::Open(link) => adb.shell(&format!("am start -a android.intent.action.VIEW -d {}", quoted(link))).and_then(began).map(done),
        Asked::Install(path) => {
            if !path.ends_with(".apk") {
                return Err("An emulator takes an .apk file.".into());
            }
            adb.run(&["install", "-r", "-t", "-d", path], None, SLOW).map(fine)
        }
        Asked::Uninstall(app) => adb.run(&["uninstall", app], None, QUICK).map(fine),
        Asked::Launch { app, words } => {
            // Its own first screen, or the one that was named with it.
            let which = if app.contains('/') {
                app.clone()
            } else {
                let told = adb.shell(&format!("cmd package resolve-activity --brief -c android.intent.category.LAUNCHER {}", quoted(app)))?;
                told.lines().rfind(|line| line.contains('/')).map(str::trim).map(str::to_owned).ok_or_else(|| format!("“{app}” is not on {}, or has no screen of its own.", device.name))?
            };
            let more: String = words.iter().map(|word| format!(" {}", quoted(word))).collect();
            adb.shell(&format!("am start -S -n {}{more}", quoted(&which))).and_then(began)?;
            let package = which.split('/').next().unwrap_or_default();
            let pid = adb.shell(&format!("pidof {}", quoted(package))).ok().and_then(|pid| pid.trim().parse::<u64>().ok());
            Ok(pid.map_or_else(J::obj, |pid| J::obj().with("pid", pid)))
        }
        Asked::End(app) => adb.shell(&format!("am force-stop {}", quoted(app))).map(fine),
        Asked::Apps => {
            // Of the system's hundreds those that a person can open.
            let told = adb.shell("pm list packages -3; cmd package query-activities --brief --components -a android.intent.action.MAIN -c android.intent.category.LAUNCHER")?;
            Ok(J::obj().with("apps", J::Arr(android_apps(&told).into_iter().map(|(system, name, id)| J::obj().with("id", id).with("name", name).with("system", system)).collect())))
        }
        Asked::Paste(text) => link()?.copy(text).map(done),
        Asked::Copied => link()?.copied().map(|text| J::obj().with("text", text)),
        Asked::Location(place) => {
            // Google's own first place, where none is given.
            let (north, east) = place.unwrap_or((37.421_998, -122.084));
            link()?.does(emulator::Order::Location(north, east));
            Ok(J::obj())
        }
        Asked::Permission { app, what, allow } => {
            let known = PERMISSIONS.iter().find(|(word, _)| word == what).map(|(_, all)| all.iter().map(|one| format!("android.permission.{one}")).collect::<Vec<_>>());
            let wanted = match known {
                Some(all) => all,
                None if what.contains('.') => vec![what.clone()],
                None => return Err(format!("“{what}” is not known. Say one of {}, or its whole name.", PERMISSIONS.map(|(word, _)| word).join(", "))),
            };
            let mut why = None;
            let mut one_did = false;
            for permission in wanted.iter().map(|one| quoted(one)) {
                let verb = if *allow == Some(true) { "grant" } else { "revoke" };
                match adb.shell(&format!("pm {verb} {} {permission}", quoted(app))) {
                    Ok(_) => one_did = true,
                    Err(said) => why = Some(said),
                }
                if allow.is_none() {
                    let _ = adb.shell(&format!("pm clear-permission-flags {} {permission} user-set user-fixed", quoted(app)));
                }
            }
            // An app that wants one of several has only that.
            if one_did { Ok(J::obj()) } else { Err(why.unwrap_or_else(|| "Android refused.".into())) }
        }
        Asked::Push { told, .. } => {
            let alert = told.get("aps").and_then(|aps| aps.get("alert"));
            let word = |key: &str| told.str(key).or_else(|| alert.and_then(|alert| alert.str(key))).unwrap_or_default().to_owned();
            let body = Some(word("body")).filter(|body| !body.is_empty()).or_else(|| alert.and_then(J::as_str).map(str::to_owned)).unwrap_or_default();
            adb.shell(&format!("cmd notification post -S bigtext -t {} moonship {}", quoted(&word("title")), quoted(&body))).map(fine)
        }
        Asked::Media(path) => {
            let name = path.rsplit('/').next().unwrap_or("file");
            let to = format!("/sdcard/Pictures/{name}");
            adb.run(&["push", path, &to], None, SLOW)?;
            adb.shell(&format!("am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d {}", quoted(&format!("file://{to}")))).map(fine)
        }
        // What opens the menu for developers in React Native, as shaking does.
        Asked::Shake => adb.shell("input keyevent 82").map(fine),
        Asked::Face(true) => {
            link()?.does(emulator::Order::Finger);
            Ok(J::obj())
        }
        Asked::Face(false) => adb.run(&["emu", "finger", "touch", "9"], None, QUICK).and_then(|_| adb.run(&["emu", "finger", "remove"], None, QUICK)).map(fine),
        Asked::Set { what, value } => set(&adb, what, value).map(done),
        Asked::Settings => settings(&adb),
        Asked::Memory => {
            let front = adb.shell("dumpsys activity activities | grep -m1 -E 'ResumedActivity|mResumedActivity'")?;
            let app = front.split(['/', ' ', '{', '}']).find(|word| word.contains('.') && !word.contains('=') && !word.ends_with(':')).ok_or("No app is open.")?.to_owned();
            adb.shell(&format!("am send-trim-memory {} RUNNING_CRITICAL", quoted(&app))).map(fine)
        }
        Asked::Keyboard(on) => adb.shell(&format!("settings put secure show_ime_with_hard_keyboard {}", u8::from(*on))).map(fine),
        Asked::Picture { path, edge, points, jpeg } => {
            if *jpeg {
                return Err("An emulator’s picture is a PNG.".into());
            }
            let link = link()?;
            let most = if *points { (f64::from(device.width.max(device.height)) / device.scale).round() as u32 } else { *edge };
            // Scaled to go into that, whichever side is the longer one.
            let picture = link.picture(most, most)?;
            let facts = crate::chat::pictures::facts(&picture).ok_or("The emulator’s picture cannot be read.")?;
            std::fs::write(path.as_deref().unwrap_or_default(), &picture).map_err(|why| format!("The picture cannot be written there: {why}"))?;
            Ok(J::obj().with("width", u64::from(facts.width)).with("height", u64::from(facts.height)))
        }
        Asked::Elements => {
            // It waits until nothing moves, and gives up where something
            // always does.
            let mut told = String::new();
            for _ in 0..3 {
                told = adb.run(&["exec-out", "uiautomator dump /dev/tty"], None, QUICK)?;
                if told.contains("<hierarchy") {
                    break;
                }
            }
            let held = with.link.as_ref().and_then(|link| link.shape().ok()).map(|shape| shape.quarter);
            elements(&told, device.scale, held)
        }
        _ => Err("An emulator cannot do that.".into()),
    }
}

fn begin(sdk: &Sdk, name: &str, with: &With) -> Result<J, String> {
    let log = with.folder.join(format!("{name}.log"));
    match tried(sdk, name, &log, false) {
        // An old graphics card, and one whose driver lacks what an emulator
        // asks for, end it as it begins. It can do without.
        Err((_, true)) => tried(sdk, name, &log, true),
        told => told,
    }
    .map_err(|(why, _)| why)
}

/// Along with why it did not begin comes whether it fell before it had drawn
/// anything.
fn tried(sdk: &Sdk, name: &str, log: &std::path::Path, plain: bool) -> Result<J, (String, bool)> {
    use std::os::unix::process::ExitStatusExt;
    let mut child = emulator::start(sdk, name, log, plain).map_err(|why| (why, false))?;
    // One that cannot begin ends soon, and says why. One that can has said
    // where it is to be found by then, and a moment later what it draws with.
    let began = std::time::Instant::now();
    let mut there: Option<std::time::Instant> = None;
    let found = loop {
        if let Ok(Some(ended)) = child.try_wait() {
            // Not where somebody ended it.
            let fell = !ended.success() && !matches!(ended.signal(), Some(crate::sys::SIGTERM | crate::sys::SIGKILL));
            return Err((emulator::why(log), fell && !emulator::draws(log)));
        }
        if there.is_none() && emulator::running(Some(&sdk.avds)).iter().any(|one| one.name == name) {
            there = Some(std::time::Instant::now());
        }
        match there {
            Some(at) if at.elapsed() > Duration::from_secs(10) || emulator::draws(log) => break true,
            None if began.elapsed() > Duration::from_secs(25) => break false,
            _ => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    // It is collected as it ends, whenever that is.
    let _ = std::thread::Builder::new().name("emulator-ends".into()).spawn(move || child.wait());
    if found { Ok(J::obj()) } else { Err(("The emulator takes unusually long to start.".into(), false)) }
}

/// Ends it, and waits until it has: what comes next needs its files.
fn stop(sdk: &Sdk, device: &Device, with: &With) -> Result<J, String> {
    let name = device.id.strip_prefix("avd:").unwrap_or(&device.id);
    let Some(one) = emulator::running(Some(&sdk.avds)).into_iter().find(|one| one.name == name) else { return Ok(J::obj()) };
    let asked = with.link.as_ref().is_some_and(|link| link.shut().is_ok());
    if !asked {
        let _ = Adb { program: sdk.adb(), serial: one.serial() }.run(&["emu", "kill"], None, QUICK);
    }
    // It first writes down where it is, so that it goes on from there.
    let until = std::time::Instant::now() + Duration::from_secs(40);
    while crate::sys::process(one.pid as crate::sys::Pid).is_some() {
        if std::time::Instant::now() > until {
            let _ = crate::sys::signal_process(one.pid as crate::sys::Pid, crate::sys::SIGTERM);
            std::thread::sleep(Duration::from_secs(2));
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(J::obj())
}

/// `am start` ends well also where nothing was started, and says so.
/// What an Android's own apps are called on its screen, which only the apps
/// themselves know.
const GOOGLES: [(&str, &str); 19] = [
    ("com.android.settings", "Settings"),
    ("com.android.chrome", "Chrome"),
    ("com.android.camera2", "Camera"),
    ("com.android.stk", "SIM Toolkit"),
    ("com.google.android.apps.bard", "Gemini"),
    ("com.google.android.apps.docs", "Drive"),
    ("com.google.android.apps.maps", "Maps"),
    ("com.google.android.apps.messaging", "Messages"),
    ("com.google.android.apps.photos", "Photos"),
    ("com.google.android.apps.safetyhub", "Safety"),
    ("com.google.android.apps.youtube.music", "YouTube Music"),
    ("com.google.android.calendar", "Calendar"),
    ("com.google.android.contacts", "Contacts"),
    ("com.google.android.deskclock", "Clock"),
    ("com.google.android.dialer", "Phone"),
    ("com.google.android.documentsui", "Files"),
    ("com.google.android.gm", "Gmail"),
    ("com.google.android.googlequicksearchbox", "Google"),
    ("com.google.android.youtube", "YouTube"),
];

/// The apps of an Android: those that were installed, a line each that begins
/// with `package:`, and the system's that open from its home screen, by their
/// first screens. Each with whether it is the system's, and its name and id.
fn android_apps(told: &str) -> Vec<(bool, &str, &str)> {
    let own: Vec<&str> = told.lines().filter_map(|line| line.trim().strip_prefix("package:")).collect();
    let mut all: Vec<(bool, &str, &str)> = own.iter().map(|id| (false, *id, *id)).collect();
    for id in told.lines().filter_map(|line| line.trim().split_once('/')).map(|(id, _)| id) {
        if !own.contains(&id) && !id.contains(char::is_whitespace) && !all.iter().any(|(.., other)| *other == id) {
            all.push((true, GOOGLES.iter().find(|(known, _)| *known == id).map_or(id, |(_, name)| *name), id));
        }
    }
    all.sort_by_key(|(system, name, _)| (*system, name.to_lowercase()));
    all
}

fn began(said: String) -> Result<(), String> {
    match said.lines().map(str::trim).find(|line| line.starts_with("Error")) {
        Some(line) if line.contains("unable to resolve Intent") => Err("No app on it opens that.".into()),
        Some(line) => Err(line.trim_start_matches("Error:").trim().to_owned()),
        None => Ok(()),
    }
}

fn set(adb: &Adb, what: &str, value: &str) -> Result<(), String> {
    let on = value == "on";
    let word = if on { "enable" } else { "disable" };
    let lines: Vec<String> = match what {
        "appearance" => vec![format!("cmd uimode night {}", if value == "dark" { "yes" } else { "no" })],
        "text" => {
            let scale = SIZES.iter().find(|(word, _)| *word == value).ok_or_else(|| format!("“{value}” is not a size of text."))?.1;
            vec![format!("settings put system font_scale {scale}")]
        }
        // Less motion: none of the system's own.
        "motion" => ["window_animation_scale", "transition_animation_scale", "animator_duration_scale"].iter().map(|one| format!("settings put global {one} {}", u8::from(!on))).collect(),
        "slow" => ["window_animation_scale", "transition_animation_scale", "animator_duration_scale"].iter().map(|one| format!("settings put global {one} {}", if on { 5 } else { 1 })).collect(),
        "contrast" => vec![format!("settings put secure high_text_contrast_enabled {}", u8::from(on))],
        "bold" => vec![format!("settings put secure font_weight_adjustment {}", if on { 300 } else { 0 })],
        "touches" => vec![format!("settings put system show_touches {}", u8::from(on))],
        "layout" => vec![format!("setprop debug.layout {on}"), "service call activity 1599295570".into()],
        "airplane" => vec![format!("cmd connectivity airplane-mode {word}")],
        "wifi" => vec![format!("svc wifi {word}")],
        "clock" => {
            let demo = |line: &str| format!("am broadcast -a com.android.systemui.demo -e command {line}");
            if value == "real" { vec![demo("exit")] } else { vec!["settings put global sysui_demo_allowed 1".into(), demo("clock -e hhmm 0941"), demo("battery -e level 100 -e plugged false"), demo("notifications -e visible false")] }
        }
        _ => return Err(format!("An emulator has no setting “{what}”.")),
    };
    adb.shell(&lines.join(" && ")).map(drop)
}

fn settings(adb: &Adb) -> Result<J, String> {
    let told = adb.shell("cmd uimode night; settings get system font_scale; settings get global window_animation_scale; settings get secure high_text_contrast_enabled; settings get system show_touches; getprop debug.layout; settings get global airplane_mode_on; settings get secure show_ime_with_hard_keyboard; settings get secure font_weight_adjustment")?;
    let mut lines = told.lines().map(str::trim);
    let mut next = || lines.next().unwrap_or_default().to_owned();
    let night = next();
    let scale: f64 = next().parse().unwrap_or(1.);
    let nearest = SIZES.iter().filter(|(word, _)| *word != "extra-small" && *word != "medium").min_by(|a, b| (a.1 - scale).abs().total_cmp(&(b.1 - scale).abs())).map_or("large", |(word, _)| word);
    let motion: f64 = next().parse().unwrap_or(1.);
    let (contrast, touches, layout, airplane, keyboard) = (next() == "1", next() == "1", next() == "true", next() == "1", next() == "1");
    let bold = next().parse::<i32>().unwrap_or(0) > 0;
    Ok(J::obj()
        .with("appearance", if night.contains("yes") { "dark" } else { "light" })
        .with("text", nearest)
        .with("motion", motion == 0.)
        .with("slow", motion > 1.)
        .with("contrast", contrast)
        .with("touches", touches)
        .with("layout", layout)
        .with("airplane", airplane)
        .with("keyboard", keyboard)
        .with("bold", bold))
}

/// What is on the screen, in words and places, in points as for a simulator.
/// An app that does not turn with the device lies on its side in the picture,
/// as it does for whoever holds one: the places are those in the picture.
fn elements(told: &str, scale: f64, held: Option<u32>) -> Result<J, String> {
    let start = told.find("<hierarchy").ok_or("Android does not say what is on its screen while something moves on it.")?;
    let turned = told[start..].split("rotation=\"").nth(1).and_then(|rest| rest.split('"').next()?.parse::<u32>().ok()).unwrap_or(0);
    // It counts the quarters the other way round.
    let own = (4 - turned % 4) % 4;
    let held = held.unwrap_or(own);
    let aside = (own + 4 - held) % 4;
    let (mut width, mut height) = (0f64, 0f64);
    for bounds in told[start..].split("bounds=\"").skip(1) {
        if let [_, _, right, bottom] = places(bounds.split('"').next().unwrap_or_default())[..] {
            (width, height) = (width.max(right), height.max(bottom));
        }
    }
    let (wide, tall) = if aside % 2 == 1 { (height, width) } else { (width, height) };
    let at = |x: f64, y: f64| {
        let (x, y) = raw(x / width.max(1.), y / height.max(1.), aside);
        (x * wide / scale, y * tall / scale)
    };
    let mut all = Vec::new();
    let mut depth = 0u64;
    for tag in told[start..].split('<').skip(1) {
        if tag.starts_with("/node") {
            depth = depth.saturating_sub(1);
            continue;
        }
        let Some(rest) = tag.strip_prefix("node") else { continue };
        let of = |name: &str| attribute(rest, name).unwrap_or_default();
        if let [left, top, right, bottom] = places(&of("bounds"))[..] {
            let ((ax, ay), (bx, by)) = (at(left, top), at(right, bottom));
            let class = of("class");
            let mut one = J::obj().with("role", class.rsplit('.').next().unwrap_or_default());
            let (text, said) = (of("text"), of("content-desc"));
            // What it is called, and what it holds where that is something else.
            let label = if said.is_empty() { &text } else { &said };
            if !label.is_empty() {
                one.set("label", label.as_str());
            }
            if !text.is_empty() && text != *label {
                one.set("value", text.as_str());
            }
            let id = of("resource-id");
            if !id.is_empty() {
                one.set("id", id.rsplit('/').next().unwrap_or(&id));
            }
            for (key, value) in [("x", ax.min(bx)), ("y", ay.min(by)), ("width", (bx - ax).abs()), ("height", (by - ay).abs())] {
                one.set(key, (value * 10.).round() / 10.);
            }
            one.set("depth", depth);
            if of("enabled") == "false" {
                one.set("off", true);
            }
            if of("clickable") == "true" {
                one.set("press", true);
            }
            all.push(one);
        }
        if !rest.trim_end().ends_with("/>") {
            depth += 1;
        }
    }
    Ok(J::obj().with("elements", J::Arr(all)).with("width", (wide / scale).round()).with("height", (tall / scale).round()).with("quarter", u64::from(held)))
}

/// `[0,10][20,30]` as four numbers.
fn places(bounds: &str) -> Vec<f64> {
    bounds.split(['[', ']', ',']).filter_map(|n| n.parse().ok()).collect()
}

/// One word of a tag, with what XML hides in it.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let raw = &tag[start..start + tag[start..].find('"')?];
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let Some(end) = rest[at..].find(';') else { break };
        let word = &rest[at + 1..at + end];
        match word {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                let number = word.strip_prefix("#x").map(|hex| u32::from_str_radix(hex, 16)).or_else(|| word.strip_prefix('#').map(str::parse));
                out.extend(number.and_then(Result::ok).and_then(char::from_u32));
            }
        }
        rest = &rest[at + end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_is_read_and_what_is_missing_is_said() {
        let read = |text: &str| Asked::read(&J::parse(text).unwrap());
        assert_eq!(read(r#"{"do":"touch"}"#), None);
        assert_eq!(read(r#"{"do":"launch","app":"dev.me","words":["-x","1"]}"#), Some(Ok(Asked::Launch { app: "dev.me".into(), words: vec!["-x".into(), "1".into()] })));
        assert_eq!(read(r#"{"do":"rename"}"#), Some(Err("“name” is missing.".into())));
        assert_eq!(read(r#"{"do":"location","north":41,"east":29}"#), Some(Ok(Asked::Location(Some((41., 29.))))));
        assert!(matches!(read(r#"{"do":"location","north":95,"east":29}"#), Some(Err(_))));
        assert_eq!(read(r#"{"do":"permission","app":"a","what":"camera","allow":"no"}"#), Some(Ok(Asked::Permission { app: "a".into(), what: "camera".into(), allow: Some(false) })));
    }

    #[test]
    fn of_an_androids_packages_those_are_told_that_a_person_can_open() {
        let told = "package:dev.me\npackage:dev.service\ncom.google.android.gm/.List\ndev.me/.Main\ncom.android.settings/.Settings\nde.maker.tool/.A\nde.maker.tool/.B\nError: no/thing\n";
        let all = android_apps(told);
        assert_eq!(all, [(false, "dev.me", "dev.me"), (false, "dev.service", "dev.service"), (true, "de.maker.tool", "de.maker.tool"), (true, "Gmail", "com.google.android.gm"), (true, "Settings", "com.android.settings")]);
    }

    #[test]
    fn a_word_in_a_page_of_androids_is_read_as_it_was_written() {
        let tag = r#"node index="0" text="Tom &amp; Ay&#351;e &lt;3" resource-id="dev.me:id/name" content-desc="" bounds="[0,10][20,30]" />"#;
        assert_eq!(attribute(tag, "text").as_deref(), Some("Tom & Ayşe <3"));
        assert_eq!(attribute(tag, "content-desc").as_deref(), Some(""));
        assert_eq!(attribute(tag, "class"), None);
    }

    #[test]
    fn a_place_is_where_the_picture_has_it_also_where_an_app_did_not_turn() {
        let told = |rotation: u32| format!(r#"UI <?xml version='1.0'?><hierarchy rotation="{rotation}"><node class="a.b.FrameLayout" bounds="[0,0][1000,2000]"><node class="a.b.Button" text="Go" clickable="true" enabled="false" bounds="[100,200][300,300]" /></node></hierarchy>"#);
        let go = |rotation: u32, held: Option<u32>| {
            let told = elements(&told(rotation), 2., held).unwrap();
            let one = &told.arr("elements")[1];
            assert_eq!((one.str("role"), one.str("label"), one.num("depth"), one.flag("off"), one.flag("press")), (Some("Button"), Some("Go"), Some(1.), true, true));
            ([told.num("width"), told.num("height")].map(Option::unwrap), ["x", "y", "width", "height"].map(|key| one.num(key).unwrap()))
        };
        assert_eq!(go(0, Some(0)), ([500., 1000.], [50., 100., 100., 50.]));
        assert_eq!(go(0, None), go(0, Some(0)));
        // It is held with its top to the left, and what is shown is not.
        assert_eq!(go(0, Some(3)), ([1000., 500.], [100., 350., 50., 100.]));
        assert_eq!(go(0, Some(1)), ([1000., 500.], [850., 50., 50., 100.]));
        assert_eq!(go(1, Some(3)).0, [500., 1000.], "both have turned");
    }

    #[test]
    fn what_android_says_went_wrong_is_told_in_one_line() {
        assert_eq!(plainly("Performing Streamed Install\nadb: failed to install x.apk: Failure [INSTALL_FAILED_VERSION_DOWNGRADE]"), "failed to install x.apk: Failure [INSTALL_FAILED_VERSION_DOWNGRADE]");
        assert_eq!(plainly("error: device 'emulator-5580' not found"), "Android is not up yet.");
        assert_eq!(began("Starting: Intent { act=VIEW dat=foo: }\nError: Activity not started, unable to resolve Intent { act=VIEW }".into()), Err("No app on it opens that.".into()));
        assert_eq!(began("Starting: Intent { cmp=a/.B }".into()), Ok(()));
        assert_eq!(quoted("it's"), "'it'\\''s'");
    }
}
