//! Apple's simulators: the Xcode they come from, and what its `simctl` does.
use super::act::Asked;
use super::device::{Device, Form, State, System};
use super::tool::{self, Ran};
use crate::chat::js::J;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const QUICK: Duration = Duration::from_secs(20);
const SLOW: Duration = Duration::from_secs(180);

/// The Xcode that this Mac's tools come from, or the one that is installed
/// where the command line tools alone were chosen.
pub fn developer() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let named = std::env::var_os("DEVELOPER_DIR").map(PathBuf::from).filter(|at| at.is_absolute());
    let chosen = std::fs::read_link("/var/db/xcode_select_link").ok();
    let usual = Some(PathBuf::from("/Applications/Xcode.app/Contents/Developer"));
    let all = [named, chosen, usual].into_iter().flatten();
    // Each name of an app leads to the folder within it.
    let within = all.map(|at| if at.extension().is_some_and(|end| end == "app") { at.join("Contents/Developer") } else { at });
    within.into_iter().find(|at| at.join("usr/bin/simctl").is_file())
}

pub fn simctl(developer: &Path, words: &[&str]) -> Command {
    let mut command = Command::new(developer.join("usr/bin/simctl"));
    command.args(words).env("DEVELOPER_DIR", developer);
    command
}

/// Begins the part that runs inside a simulator, whose standard input and
/// output are this process's.
pub fn within(developer: &Path, id: &str, program: &Path) -> Command {
    simctl(developer, &["spawn", id, &program.to_string_lossy()])
}

/// What went wrong, in Apple's words but without their numbers.
fn plainly(ran: &Ran) -> String {
    let lines: Vec<&str> = ran.err.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let told: Vec<&str> = lines.iter().filter(|line| !line.starts_with("An error was encountered") && !line.starts_with("Underlying error")).copied().collect();
    match told.as_slice() {
        [] => lines.first().map_or_else(|| "The simulator refused.".into(), |line| (*line).to_owned()),
        [one] => (*one).to_owned(),
        // The last says why, the first only that.
        several => format!("{} {}", several[0], several[several.len() - 1]),
    }
}

fn did(developer: &Path, words: &[&str], input: Option<&[u8]>, within: Duration) -> Result<String, String> {
    let ran = tool::run(&mut simctl(developer, words), input, within)?;
    if ran.fine { Ok(ran.text()) } else { Err(plainly(&ran)) }
}

/// One of the list that `moonship-simulator` tells.
pub fn device(told: &J) -> Option<Device> {
    let word = |key: &str| told.str(key).unwrap_or_default().to_owned();
    let number = |key: &str| told.num(key).unwrap_or(0.);
    let form = match told.str("family") {
        Some("iPhone") if told.flag("folds") => Form::Foldable,
        Some("iPhone" | "iPod touch" | "iPod") => Form::Phone,
        Some("iPad") => Form::Tablet,
        Some("Apple Watch") => Form::Watch,
        _ => Form::Other,
    };
    let state = match number("state") as u32 {
        3 => State::On,
        2 => State::Starting,
        4 => State::Stopping,
        _ => State::Off,
    };
    let system = word("system");
    Some(Device {
        id: told.str("id")?.to_owned(),
        system: System::Ios,
        form,
        name: word("name"),
        model: word("model"),
        broken: (!told.flag("able")).then(|| "Its system is not installed in Xcode any more.".to_owned()),
        // The name of one that is gone is nowhere but in its number.
        version: if system.is_empty() { named(&word("runtime")) } else { system },
        state,
        serial: None,
        last: number("last") as u64,
        width: number("width") as u32,
        height: number("height") as u32,
        scale: number("scale").max(1.),
        users: Vec::new(),
        hinge: None,
        deaf: None,
    })
}

/// "iOS 26.1" of `com.apple.CoreSimulator.SimRuntime.iOS-26-1`.
fn named(runtime: &str) -> String {
    let last = runtime.rsplit('.').next().unwrap_or_default();
    let mut parts = last.splitn(2, '-');
    let (system, version) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default().replace('-', "."));
    format!("{system} {version}").trim().to_owned()
}

/// The kinds that can be made here: each system that is installed, with the
/// devices it runs on, as Apple orders them.
pub fn kinds(developer: &Path) -> Result<J, String> {
    let told = J::parse(&did(developer, &["list", "-j", "runtimes"], None, QUICK)?).ok_or("Xcode does not say what it has.")?;
    Ok(kinds_of(&told))
}

/// The systems of a list of runtimes, the newest first. One can be installed
/// in parts that share its name, each for some kinds of devices: to whoever
/// chooses it is one, and each kind has the part that it runs with.
fn kinds_of(told: &J) -> J {
    let mut systems: Vec<(String, String, Vec<J>)> = Vec::new();
    for runtime in told.arr("runtimes").iter().rev().filter(|one| one.flag("isAvailable")) {
        let (Some(id), Some(name)) = (runtime.str("identifier"), runtime.str("name")) else { continue };
        let kind = |kind: &J| {
            let family = kind.str("productFamily").filter(|family| matches!(*family, "iPhone" | "iPad" | "Apple Watch"))?;
            Some(J::obj().with("id", kind.str("identifier")?).with("name", kind.str("name")?).with("family", family).with("system", id))
        };
        let mut kinds: Vec<J> = runtime.arr("supportedDeviceTypes").iter().filter_map(kind).collect();
        match systems.iter_mut().find(|(_, one, _)| one == name) {
            Some((of, _, all)) if kinds.len() > all.len() => {
                kinds.append(all);
                (*of, *all) = (id.to_owned(), kinds);
            }
            Some((_, _, all)) => all.append(&mut kinds),
            None if kinds.is_empty() => {}
            None => systems.push((id.to_owned(), name.to_owned(), kinds)),
        }
    }
    systems.sort_by_key(|(_, name, _)| !name.starts_with("iOS"));
    J::Arr(systems.into_iter().map(|(id, name, kinds)| J::obj().with("id", id).with("name", name).with("kinds", J::Arr(kinds))).collect())
}

/// Waits until one that was begun is up.
pub fn up(developer: &Path, id: &str) -> Result<(), String> {
    did(developer, &["bootstatus", id], None, 2 * SLOW).map(drop)
}

/// Everything that `simctl` alone can do. What needs the helper or the part
/// inside the simulator is done before it comes here.
pub fn act(developer: &Path, device: Option<&Device>, asked: &Asked) -> Result<J, String> {
    let fine = |_: String| J::obj();
    let run = |words: &[&str], within: Duration| did(developer, words, None, within);
    if let Asked::Create { name, kind, system } = asked {
        // Without a system the newest that this kind runs on.
        let mut words = vec!["create", name, kind];
        words.extend(system.as_deref());
        return run(&words, SLOW).map(|id| J::obj().with("id", id));
    }
    let device = device.ok_or("Which device?")?;
    let id = device.id.as_str();
    let running = || if device.state.runs() { Ok(()) } else { Err(format!("{} is off.", device.name)) };
    match asked {
        Asked::Start => match run(&["boot", id], SLOW) {
            Err(why) if why.contains("current state: Boot") => Ok(J::obj()),
            other => other.map(fine),
        },
        Asked::Stop => run(&["shutdown", id], SLOW).map(fine),
        Asked::Restart => {
            if device.state != State::Off {
                run(&["shutdown", id], SLOW)?;
            }
            run(&["boot", id], SLOW).map(fine)
        }
        Asked::Erase => {
            if device.state != State::Off {
                run(&["shutdown", id], SLOW)?;
            }
            run(&["erase", id], SLOW)?;
            if device.state.runs() { run(&["boot", id], SLOW).map(fine) } else { Ok(J::obj()) }
        }
        Asked::Delete => {
            if device.state != State::Off {
                run(&["shutdown", id], SLOW)?;
            }
            run(&["delete", id], SLOW).map(fine)
        }
        Asked::Rename(name) => run(&["rename", id, name], QUICK).map(fine),
        Asked::Open(link) => running().and_then(|()| run(&["openurl", id, link], QUICK)).map(fine),
        Asked::Install(path) => {
            running()?;
            run(&["install", id, path], SLOW).map(fine)
        }
        Asked::Uninstall(app) => run(&["uninstall", id, app], QUICK).map(fine),
        Asked::Launch { app, words } => {
            running()?;
            let mut all = vec!["launch", "--terminate-running-process", id, app];
            all.extend(words.iter().map(String::as_str));
            let told = run(&all, SLOW)?;
            let pid = told.rsplit(' ').next().and_then(|pid| pid.parse::<u32>().ok());
            Ok(pid.map_or_else(J::obj, |pid| J::obj().with("pid", u64::from(pid))))
        }
        Asked::End(app) => match run(&["terminate", id, app], QUICK) {
            // It does not run: that is what was wanted.
            Err(why) if why.contains("found nothing to terminate") => Ok(J::obj()),
            other => other.map(fine),
        },
        Asked::Apps => {
            running()?;
            apps(developer, id)
        }
        Asked::Paste(text) => did(developer, &["pbcopy", id], Some(text.as_bytes()), QUICK).map(fine),
        Asked::Copied => run(&["pbpaste", id], QUICK).map(|text| J::obj().with("text", text)),
        Asked::Location(None) => run(&["location", id, "clear"], QUICK).map(fine),
        Asked::Location(Some((north, east))) => run(&["location", id, "set", &format!("{north},{east}")], QUICK).map(fine),
        Asked::Permission { app, what, allow } => {
            if !ALLOWED.contains(&what.as_str()) && what != "siri" {
                return Err(format!("Nobody can give “{what}” to an app of a simulator from outside. Have the app ask for it, and answer with moonship device tap. What can be given: {}.", ALLOWED[1..].join(", ")));
            }
            let verb = match allow {
                Some(true) => "grant",
                Some(false) => "revoke",
                None => "reset",
            };
            run(&["privacy", id, verb, what, app], QUICK).map(fine)
        }
        Asked::Push { app, told } => {
            running()?;
            did(developer, &["push", id, app, "-"], Some(told.text().as_bytes()), QUICK).map(fine).map_err(|why| {
                // Its own words are of a “source” that a “repository” could not save.
                if why.contains("not authorized") { "The app may not show notifications yet. Open it, allow them, then send it again.".into() } else { why }
            })
        }
        Asked::Media(path) => run(&["addmedia", id, path], SLOW).map(fine),
        Asked::Shake => note(developer, id, "com.apple.UIKit.SimulatorShake"),
        Asked::Face(fits) => {
            // Somebody has to be known to it before anybody can be.
            run(&["spawn", id, "notifyutil", "-s", "com.apple.BiometricKit.enrollmentChanged", "1"], QUICK)?;
            note(developer, id, "com.apple.BiometricKit.enrollmentChanged")?;
            let end = if *fits { "match" } else { "nomatch" };
            note(developer, id, &format!("com.apple.BiometricKit_Sim.pearl.{end}"))?;
            note(developer, id, &format!("com.apple.BiometricKit_Sim.fingerTouch.{end}"))
        }
        Asked::Set { what, value } => {
            let on = || if value == "on" { "enabled" } else { "disabled" };
            match what.as_str() {
                "appearance" => run(&["ui", id, "appearance", value], QUICK).map(fine),
                "contrast" => run(&["ui", id, "increase_contrast", on()], QUICK).map(fine),
                "text" => run(&["ui", id, "content_size", value], QUICK).map(fine),
                "clock" if value == "real" => run(&["status_bar", id, "clear"], QUICK).map(fine),
                "clock" => run(&["status_bar", id, "override", "--time", "9:41", "--batteryState", "charged", "--batteryLevel", "100", "--wifiBars", "3", "--cellularBars", "4", "--cellularMode", "active"], QUICK).map(fine),
                _ => Err(format!("A simulator has no setting “{what}”.")),
            }
        }
        Asked::Settings => {
            running()?;
            let told = |option: &str| run(&["ui", id, option], QUICK).ok().filter(|said| said != "unsupported" && said != "unknown");
            let mut all = J::obj();
            // One after the other they take a second and a half.
            let [look, contrast, text] = std::thread::scope(|scope| {
                ["appearance", "increase_contrast", "content_size"].map(|option| scope.spawn(move || told(option))).map(|one| one.join().ok().flatten())
            });
            if let Some(look) = look {
                all.set("appearance", look);
            }
            if let Some(contrast) = contrast {
                all.set("contrast", contrast == "enabled");
            }
            if let Some(text) = text {
                all.set("text", text);
            }
            Ok(all)
        }
        _ => Err("A simulator cannot do that.".into()),
    }
}

/// Whether its screen is off, as the system inside says.
pub fn asleep(developer: &Path, id: &str) -> bool {
    did(developer, &["spawn", id, "notifyutil", "-g", "com.apple.springboard.hasBlankedScreen"], None, QUICK).is_ok_and(|told| told.trim_end().ends_with(" 1"))
}

/// Tells the system inside what its own menu in Simulator tells it.
fn note(developer: &Path, id: &str, name: &str) -> Result<J, String> {
    did(developer, &["spawn", id, "notifyutil", "-p", name], None, QUICK).map(|_| J::obj())
}

/// What is told as an app and has no place on any Home Screen, besides the
/// wallpapers.
const PARTS: [&str; 14] = [
    "com.apple.springboard",
    "com.apple.webapp",
    "com.apple.PreviewShell",
    "com.apple.SystemIntents",
    "com.apple.ShortcutsActions",
    "com.apple.EscrowSecurityAlert",
    "com.apple.assistivetouchd",
    "com.apple.commandandcontrol",
    "com.apple.fullkeyboardaccess",
    "com.apple.livetranscriptionui",
    "com.apple.VoiceOverTouch",
    "com.apple.NanoUniverse.AegirProxyApp",
    "com.apple.CarPlayApp",
    "com.apple.TVRemoteApp",
];

fn apps(developer: &Path, id: &str) -> Result<J, String> {
    let told = did(developer, &["listapps", id], None, QUICK)?;
    let ran = tool::run(Command::new("/usr/bin/plutil").args(["-convert", "json", "-o", "-", "-"]), Some(told.as_bytes()), QUICK)?;
    let all = J::parse(&ran.text()).ok_or("The simulator does not say which apps it has.")?;
    let mut apps: Vec<(bool, String, String)> = all
        .members()
        .iter()
        .filter(|(id, _)| !PARTS.contains(&id.as_str()) && !id.contains("Poster"))
        .map(|(id, app)| {
            let name = app.str("CFBundleDisplayName").or(app.str("CFBundleName")).unwrap_or(id);
            (app.str("ApplicationType") != Some("User"), name.to_owned(), id.clone())
        })
        .collect();
    apps.sort_by_key(|(systems, name, _)| (*systems, name.to_lowercase()));
    let apps = apps.into_iter().map(|(systems, name, id)| J::obj().with("id", id).with("name", name).with("system", systems));
    Ok(J::obj().with("apps", J::Arr(apps.collect())))
}

/// The name of an app's program, by which the system knows its lines.
pub fn program_of(developer: &Path, id: &str, app: &str) -> Result<String, String> {
    let folder = did(developer, &["get_app_container", id, app, "app"], None, QUICK).map_err(|_| format!("“{app}” is not on it. moonship device apps shows what is."))?;
    let told = tool::run(Command::new("/usr/bin/plutil").args(["-extract", "CFBundleExecutable", "raw", "-o", "-"]).arg(Path::new(&folder).join("Info.plist")), None, QUICK)?;
    Some(told.text()).filter(|name| told.fine && !name.is_empty()).ok_or_else(|| format!("“{app}” does not say what its program is."))
}

/// What `simctl` can allow an app without anybody answering on the screen.
const ALLOWED: [&str; 12] = ["all", "calendar", "contacts", "contacts-limited", "location", "location-always", "media-library", "microphone", "motion", "photos", "photos-add", "reminders"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_system_in_two_parts_is_one_and_each_kind_has_its_part() {
        let kind = |id: &str, family: &str| format!(r#"{{"identifier":"{id}","name":"{id}","productFamily":"{family}"}}"#);
        let runtime = |id: &str, name: &str, kinds: &[String]| format!(r#"{{"identifier":"{id}","name":"{name}","isAvailable":true,"supportedDeviceTypes":[{}]}}"#, kinds.join(","));
        let told = [
            runtime("i-26", "iOS 26.0", &[kind("17", "iPhone")]),
            runtime("i-27", "iOS 27.2", &[kind("18", "iPhone"), kind("pad", "iPad")]),
            runtime("i-27-duo", "iOS 27.2", &[kind("duo", "iPhone")]),
            runtime("tv", "tvOS 27.2", &[kind("box", "Apple TV")]),
            runtime("w", "watchOS 27.2", &[kind("watch", "Apple Watch")]),
        ];
        let systems = kinds_of(&J::parse(&format!(r#"{{"runtimes":[{}]}}"#, told.join(","))).unwrap());
        let read: Vec<String> = systems.as_arr().iter().map(|one| format!("{} {}", one.str("id").unwrap(), one.arr("kinds").iter().map(|kind| format!("{}@{}", kind.str("id").unwrap(), kind.str("system").unwrap())).collect::<Vec<_>>().join(" "))).collect();
        assert_eq!(read, ["i-27 18@i-27 pad@i-27 duo@i-27-duo", "i-26 17@i-26", "w watch@w"]);
    }

    #[test]
    fn a_simulator_is_read_from_what_the_helper_tells_of_it() {
        let told = r#"{"id":"A","name":"Work","state":3,"able":true,"type":"t","model":"iPhone Duo","family":"iPhone","runtime":"com.apple.CoreSimulator.SimRuntime.iOS-27-2","system":"iOS 27.2","last":12,"width":1398,"height":2034,"scale":3,"folds":true}"#;
        let one = device(&J::parse(told).unwrap()).unwrap();
        assert_eq!((one.state, one.form, one.version.as_str(), one.broken), (State::On, Form::Foldable, "iOS 27.2", None));
        let gone = told.replace("\"iOS 27.2\"", "\"\"").replace("true", "false").replace(":3,\"able", ":1,\"able");
        let one = device(&J::parse(&gone).unwrap()).unwrap();
        assert_eq!((one.state, one.form, one.version.as_str(), one.broken.is_some()), (State::Off, Form::Phone, "iOS 27.2", true));
    }

    #[test]
    fn what_apple_says_went_wrong_is_told_without_its_numbers() {
        let ran = |err: &str| Ran { fine: false, out: Vec::new(), err: err.into() };
        let told = "An error was encountered processing the command (domain=FBSOpenApplicationServiceErrorDomain, code=4):\nSimulator device failed to launch nope.nope.\nUnderlying error (domain=FBSOpenApplicationServiceErrorDomain, code=4):\n\tThe request to open \"nope.nope\" failed.\n";
        assert_eq!(plainly(&ran(told)), "Simulator device failed to launch nope.nope. The request to open \"nope.nope\" failed.");
        assert_eq!(plainly(&ran("Invalid device: x\n")), "Invalid device: x");
        assert_eq!(plainly(&ran("")), "The simulator refused.");
    }
}
