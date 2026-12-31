//! `moonship device …`: what an agent, or a person in a Terminal, does with
//! the simulators and emulators of this computer.
use super::device::{Device, State, find, only};
use super::mp4::Film;
use super::wire::{Encoded, Said};
use super::Asks;
use crate::chat::js::J;
use std::fmt::Display;
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

pub const HELP: &str = r#"See and use this computer's iOS simulators and Android emulators. The user sees
the same screen live in Moonship, under Devices in the right panel and on their
phone.

moonship device list [--json]              every device, those that run first
moonship device start <name>               start one, and wait until it is up
moonship device stop|restart|erase <name>
moonship device kinds [--json]             the kinds of devices that can be made here
moonship device create <name> <kind> [<system>]   e.g. create Work "iPhone 17"
moonship device rename <name> <new name>
moonship device delete <name>
moonship device show                       bring it in front of the user

moonship device picture [<file.png>]       its screen as a picture, and prints where
moonship device screen [--json]            what is on it, in words, each with its place
moonship device tap <x> <y>                or: tap "<label>"
moonship device hold <x> <y> [<seconds>]   or: hold "<label>"
moonship device swipe up|down|left|right   or: swipe <x> <y> <x> <y>
moonship device type <text>                into the field that has the cursor
moonship device key <key>                  return, tab, delete, escape, up, cmd+a …
moonship device press <button>             home, back, switcher, lock, volumeup, volumedown
moonship device turn left|right|portrait|landscape
moonship device fold open|half|closed|<degrees>
moonship device wait "<label>" [<seconds>] until that is on its screen

moonship device install <path>             an .app or an .apk
moonship device launch <app> [<words>…]    by its id, started anew
moonship device end|uninstall <app>
moonship device apps [--all]
moonship device open <link>                a web address or a link into an app
moonship device logs [<app>]               what it writes, from now on
                                           --for <seconds>, or --last <seconds>
moonship device record <file.mp4> [--for <seconds>]   until Ctrl-C otherwise

moonship device settings
moonship device set appearance dark|light
moonship device set text small|large|extra-large|accessibility-large …
moonship device set motion|contrast|bold on|off      motion on: as little as can be
moonship device set clock demo|real        9:41 and full bars, for pictures
moonship device location <latitude> <longitude>      or: location clear
moonship device permission allow|deny|ask <what> <app>   camera, microphone, location,
                                           photos, contacts, calendar, notifications …
moonship device push <app> <title> [<text>]          or: push <app> <file.json>
moonship device copy <text>                into its clipboard; copied prints what is in it
moonship device add <file>                 a photo or a video into its library
moonship device face yes|no                a face or a finger that is known, or is not
moonship device shake|memory               the shake, and the warning that memory is short

Places are in points of the screen as it stands upright, with 0 0 at its top
left. screen gives them, and picture is as large, so a place in the picture is
the same place. --full has all of its pixels.
Commands go to the device that you used last, or to the only one that runs.
Say another with --on "<name>".
The devices of another computer: moonship --on <computer> device list, and so on
with every command. The files for install and add are those of that computer.
A typical round: start, install, launch, screen, tap, screen again."#;

/// The numbers of keys in USB HID that have no letter.
const KEYS: [(&str, u32); 26] = [
    ("return", 40),
    ("enter", 40),
    ("escape", 41),
    ("esc", 41),
    ("delete", 42),
    ("backspace", 42),
    ("tab", 43),
    ("space", 44),
    ("forwarddelete", 76),
    ("home", 74),
    ("end", 77),
    ("pageup", 75),
    ("pagedown", 78),
    ("right", 79),
    ("left", 80),
    ("down", 81),
    ("up", 82),
    ("cmd", 227),
    ("command", 227),
    ("meta", 227),
    ("shift", 225),
    ("alt", 226),
    ("option", 226),
    ("ctrl", 224),
    ("control", 224),
    ("menu", 101),
];

/// How long an app has to draw what a finger or a key did.
const SETTLES: Duration = Duration::from_millis(250);
/// What is done with a finger, a key or the device itself.
const MOVES: [&str; 8] = ["tap", "hold", "swipe", "type", "key", "press", "turn", "fold"];
const QUICK: Duration = Duration::from_secs(30);
const SLOW: Duration = Duration::from_secs(300);

pub fn run(args: &[&str]) -> Result<ExitCode, String> {
    let (on, mut rest) = on(args)?;
    let json = rest.contains(&"--json");
    rest.retain(|word| *word != "--json");
    match rest.as_slice() {
        ["help" | "--help" | "-h", ..] => println!("{HELP}"),
        [] | ["list", ..] => list(json)?,
        ["logs", more @ ..] => logs(on, more)?,
        _ => {
            let mut it = Do::new(on, crate::cli::terminal(), SLOW)?;
            let done = it.does(&rest, json);
            print!("{}", it.told);
            done?;
            // Whoever looks next sees what came of it.
            if MOVES.contains(&rest[0]) {
                std::thread::sleep(SETTLES);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The same for an agent's tool in `terminal`, which waits so long: what it is
/// to read.
pub fn said(terminal: u32, on: Option<&str>, words: &[&str], patience: Duration) -> Result<String, String> {
    let mut it = Do::new(on, Some(terminal), patience)?;
    it.does(words, false)?;
    if words.first().is_some_and(|what| MOVES.contains(what)) {
        std::thread::sleep(SETTLES);
    }
    Ok(it.told)
}

/// The devices of this computer, as the process that shows them tells of them.
pub fn listed() -> Result<J, String> {
    devices(&mut Asks::new()?).map(|(_, told)| told)
}

/// The screen of one as a PNG, in base64: as large as it is in points, or
/// `full` with all of its pixels.
pub fn pictured(terminal: u32, on: Option<&str>, full: bool) -> Result<String, String> {
    let told = Do::new(on, Some(terminal), QUICK)?.it(J::obj().with("do", "picture").with("points", !full).with("bytes", true))?;
    told.str("bytes").map(str::to_owned).ok_or_else(|| "The picture came broken.".into())
}

/// Which device `--on` names, wherever it stands, and the other words. Those
/// that go to an app that is launched are the app's.
fn on<'a>(args: &[&'a str]) -> Result<(Option<&'a str>, Vec<&'a str>), String> {
    let (mut on, mut rest) = (None, args.to_vec());
    while let Some(at) = rest.iter().position(|word| *word == "--on") {
        let Some(name) = rest.get(at + 1) else { return Err("Which one? Say --on \"<name>\", as moonship device list has it.".into()) };
        if rest[0] == "launch" && at > 2 && at + 2 < rest.len() {
            break;
        }
        on = Some(*name);
        rest.drain(at..at + 2);
    }
    Ok((on, rest))
}

fn devices(asks: &mut Asks) -> Result<(Vec<Device>, J), String> {
    // Whoever follows is told once both systems were looked at.
    asks.say(&J::obj().with("do", "follow"))?;
    let until = Instant::now() + QUICK;
    while let Some(told) = asks.next(until)? {
        if told.str("is") == Some("devices") {
            let mut all: Vec<Device> = told.arr("devices").iter().filter_map(Device::read).collect();
            all.sort_by_key(|one| (one.state, std::cmp::Reverse(one.last)));
            return Ok((all, told));
        }
    }
    Err("The devices of this computer do not answer.".into())
}

fn list(json: bool) -> Result<(), String> {
    let (all, told) = devices(&mut Asks::new()?)?;
    if json {
        println!("{}", told.pretty());
        return Ok(());
    }
    let width = |of: fn(&Device) -> &str| all.iter().map(|one| of(one).chars().count()).max().unwrap_or(0);
    let (name, model, version) = (width(|one| &one.name), width(|one| &one.model), width(|one| &one.version));
    for one in &all {
        let state = one.broken.as_deref().map_or_else(|| one.state.word().to_owned(), |why| format!("cannot be started: {why}"));
        println!("{:name$}  {:model$}  {:version$}  {state}{}", one.name, one.model, one.version, one.serial.as_deref().map(|serial| format!("  {serial}")).unwrap_or_default());
    }
    if all.is_empty() {
        println!("There is no simulator or emulator yet. moonship device kinds shows what can be made here.");
    }
    for part in ["ios", "android"] {
        if let Some(why) = told.get(part).and_then(|part| part.str("why")) {
            println!("{why}");
        }
    }
    Ok(())
}

/// One command, with the device it goes to.
struct Do<'a> {
    asks: Asks,
    all: Vec<Device>,
    on: Option<&'a str>,
    terminal: Option<u32>,
    /// How large its screen is, in points.
    size: Option<(f64, f64)>,
    /// How long it waits for a device at most.
    patience: Duration,
    /// What whoever asked is to read.
    told: String,
}

impl<'a> Do<'a> {
    /// For the Terminal it is asked in.
    fn new(on: Option<&'a str>, terminal: Option<u32>, patience: Duration) -> Result<Self, String> {
        let mut asks = Asks::new()?;
        let all = devices(&mut asks)?.0;
        // The Terminals of another computer have numbers of their own.
        let terminal = terminal.filter(|_| away().is_none());
        Ok(Self { asks, all, on, terminal, size: None, patience, told: String::new() })
    }

    fn tells(&mut self, line: impl Display) {
        self.told += &format!("{line}\n");
    }

    /// The one that was named, the one that this Terminal used last, or the
    /// only one that runs.
    fn device(&self) -> Result<Device, String> {
        if self.on.is_none()
            && let Some(terminal) = self.terminal
        {
            let mine: Vec<&Device> = self.all.iter().filter(|one| one.state.runs() && one.users.contains(&terminal)).collect();
            if let [one] = mine.as_slice() {
                return Ok((*one).clone());
            }
        }
        find(&self.all, self.on).cloned()
    }

    fn ask(&mut self, device: &Device, told: J, within: Duration) -> Result<J, String> {
        if let Some(terminal) = self.terminal {
            self.asks.say(&J::obj().with("do", "use").with("device", device.id.as_str()).with("terminal", u64::from(terminal)))?;
        }
        self.asks.ask(told.with("device", device.id.as_str()), within.min(self.patience))
    }

    /// Asks the device this command goes to.
    fn it(&mut self, told: J) -> Result<J, String> {
        let device = self.device()?;
        self.ask(&device, told, SLOW)
    }

    fn does(&mut self, args: &[&str], json: bool) -> Result<(), String> {
        let verb = |what: &str| J::obj().with("do", what);
        match args {
            [what @ ("start" | "stop" | "restart" | "erase" | "delete" | "rename"), name, more @ ..] => {
                let device = if ["erase", "delete", "rename"].contains(what) { only(&self.all, name)? } else { find(&self.all, Some(name))? }.clone();
                let told = match (*what, more) {
                    ("rename", [new]) => verb("rename").with("name", *new),
                    ("rename", _) => return Err("moonship device rename <name> <new name>".into()),
                    _ => verb(what),
                };
                self.ask(&device, told, SLOW)?;
                self.tells(format!("{} {}", device.name, match *what {
                    "start" | "restart" => format!("is up: {}, {}.", device.model, device.version),
                    "stop" => "is off.".into(),
                    "erase" => "is as new.".into(),
                    "delete" => "is gone.".into(),
                    _ => format!("is called {} now.", more[0]),
                }));
                Ok(())
            }
            // The one that --on names, or for these two that which is in use.
            [what @ ("start" | "stop" | "restart" | "erase" | "delete")] => match (self.on, *what) {
                (Some(name), _) => self.does(&[*what, name], json),
                (None, "stop" | "restart") => {
                    let id = self.device()?.id;
                    self.does(&[*what, &id], json)
                }
                _ => Err("Which one? moonship device list shows them.".into()),
            },
            ["kinds"] => self.kinds(json),
            ["create", name, kind, system @ ..] => self.create(name, kind, system.first().copied()),
            ["show"] => {
                let (device, terminal) = (self.device()?, self.terminal.unwrap_or(0));
                self.ask(&device, verb("show").with("terminal", u64::from(terminal)), QUICK).map(drop)
            }
            ["picture", more @ ..] => self.picture(more),
            ["screen"] => self.screen(json),
            ["tap", place @ ..] => self.press(place, Duration::from_millis(60), "Tapped"),
            ["hold", place @ ..] => {
                let (place, seconds) = match place {
                    [x, y, seconds] => (&[*x, *y][..], seconds.parse().map_err(|_| "How many seconds?")?),
                    [label, seconds] if label.parse::<f64>().is_err() && seconds.parse::<f64>().is_ok() => (&[*label][..], seconds.parse().unwrap_or(1.)),
                    place => (place, 1.),
                };
                self.press(place, Duration::from_secs_f64(f64::clamp(seconds, 0.1, 60.)), "Held")
            }
            ["swipe", more @ ..] => self.swipe(more),
            ["type", text] => self.it(verb("text").with("text", *text)).map(drop),
            ["key", key] => self.key(key),
            ["press", button] => self.it(verb("press").with("button", *button)).map(drop),
            ["turn", to] => {
                if self.it(verb("turn").with("to", *to))?.flag("stays") {
                    self.tells("The device is turned. What is open on it does not turn with it.");
                }
                Ok(())
            }
            ["fold", to] => {
                let to = to.parse::<f64>().map_or_else(|_| J::from(*to), J::from);
                self.it(verb("fold").with("to", to)).map(drop)
            }
            ["wait", label, seconds @ ..] => {
                let seconds: f64 = seconds.first().map_or(Ok(15.), |seconds| seconds.parse().map_err(|_| "How many seconds?"))?;
                self.wait(label, Duration::from_secs_f64(seconds.clamp(0.1, 600.)).min(self.patience))
            }
            ["install", path] => self.it(verb("install").with("path", there(path)?)).map(drop),
            ["launch", app, words @ ..] => {
                let words: Vec<J> = words.iter().map(|word| J::from(*word)).collect();
                let told = self.it(verb("launch").with("app", *app).with("words", J::Arr(words)))?;
                self.tells(format!("{app} is open{}.", told.num("pid").map(|pid| format!(", process {pid}")).unwrap_or_default()));
                Ok(())
            }
            [what @ ("end" | "uninstall"), app] => self.it(verb(what).with("app", *app)).map(drop),
            ["apps", all @ ..] => {
                let told = self.it(verb("apps"))?;
                if json {
                    self.tells(J::Arr(told.arr("apps").to_vec()).pretty());
                    return Ok(());
                }
                let mut none = true;
                for app in told.arr("apps").iter().filter(|app| all.contains(&"--all") || !app.flag("system")) {
                    let (id, name) = (app.str("id").unwrap_or_default(), app.str("name").unwrap_or_default());
                    self.tells(format!("{id}{}", if name == id { String::new() } else { format!("  {name}") }));
                    none = false;
                }
                if none {
                    self.tells("No app was installed on it. --all shows those of the system.");
                }
                Ok(())
            }
            ["open", link] => self.it(verb("open").with("link", *link)).map(drop),
            ["record", path, more @ ..] => self.record(Path::new(path), seconds(more)?),
            ["settings"] => {
                let told = self.it(verb("settings"))?;
                for (name, value) in told.members().iter().filter(|(name, _)| name != "answer") {
                    self.tells(format!("{name} {}", match value {
                        J::Bool(on) => if *on { "on" } else { "off" }.to_owned(),
                        J::Str(word) => word.clone(),
                        other => other.text(),
                    }));
                }
                Ok(())
            }
            ["set", what, value] => self.it(verb("set").with("what", *what).with("value", *value)).map(drop),
            ["location", "clear"] => self.it(verb("location")).map(drop),
            ["location", north, east] => {
                let number = |word: &str| word.trim_end_matches(',').parse::<f64>().map_err(|_| format!("“{word}” is not a number."));
                self.it(verb("location").with("north", number(north)?).with("east", number(east)?)).map(drop)
            }
            ["permission", allow @ ("allow" | "deny" | "ask"), what, app] => {
                let word = match *allow {
                    "allow" => "yes",
                    "deny" => "no",
                    _ => "ask",
                };
                self.it(verb("permission").with("allow", word).with("what", *what).with("app", *app)).map(drop)
            }
            ["push", app, file] if file.ends_with(".json") => {
                let told = std::fs::read_to_string(file).map_err(|why| format!("{file}: {why}"))?;
                let told = J::parse(&told).ok_or_else(|| format!("{file} is not JSON."))?;
                self.it(verb("push").with("app", *app).with("told", told)).map(drop)
            }
            ["push", app, title, more @ ..] => {
                let mut alert = J::obj().with("title", *title);
                if let Some(text) = more.first() {
                    alert.set("body", *text);
                }
                self.it(verb("push").with("app", *app).with("told", J::obj().with("aps", J::obj().with("alert", alert).with("sound", "default")))).map(drop)
            }
            ["copy", text] => self.it(verb("paste").with("text", *text)).map(drop),
            ["copied"] => {
                let copied = self.it(verb("copied"))?;
                self.tells(copied.str("text").unwrap_or_default());
                Ok(())
            }
            ["add", file] => self.it(verb("media").with("path", there(file)?)).map(drop),
            ["face", fits @ ("yes" | "no")] => self.it(verb("face").with("fits", *fits)).map(drop),
            [what @ ("shake" | "memory")] => self.it(verb(what)).map(drop),
            _ => Err(format!("moonship device does not know that. Its commands:\n\n{HELP}")),
        }
    }

    fn kinds(&mut self, json: bool) -> Result<(), String> {
        let told = self.asks.ask(J::obj().with("do", "kinds"), QUICK)?;
        if json {
            self.tells(told.pretty());
            return Ok(());
        }
        let mut none = true;
        for system in ["ios", "android"].iter().flat_map(|part| told.arr(part)) {
            let names: Vec<&str> = system.arr("kinds").iter().filter_map(|kind| kind.str("name")).collect();
            self.tells(format!("{}: {}", system.str("name").unwrap_or_default(), names.join(", ")));
            none = false;
        }
        if none {
            self.tells("Nothing to make a device from is installed. Xcode brings iOS, and Android Studio Android.");
        }
        Ok(())
    }

    fn create(&mut self, name: &str, kind: &str, system: Option<&str>) -> Result<(), String> {
        let told = self.asks.ask(J::obj().with("do", "kinds"), QUICK)?;
        let same = |told: &J, word: &str| told.str("name").is_some_and(|name| name.eq_ignore_ascii_case(word)) || told.str("id") == Some(word);
        let begins = |told: &J, word: &str| told.str("name").is_some_and(|name| name.to_lowercase().starts_with(&word.to_lowercase()));
        let systems: Vec<&J> = ["ios", "android"].iter().flat_map(|part| told.arr(part)).filter(|one| system.is_none_or(|word| same(one, word) || begins(one, word))).collect();
        if systems.is_empty() {
            return Err(system.map_or_else(|| "Nothing to make a device from is installed. Xcode brings iOS, and Android Studio Android.".into(), |word| format!("“{word}” is not installed. moonship device kinds shows what is.")));
        }
        let found = systems.iter().find_map(|one| one.arr("kinds").iter().find(|of| same(of, kind)).map(|of| (*one, of)));
        let (system, kind) = found.ok_or_else(|| format!("There is no kind of device “{kind}” here. moonship device kinds shows them all."))?;
        let word = |told: &J, key: &str| told.str(key).unwrap_or_default().to_owned();
        let runs = kind.str("system").map_or_else(|| word(system, "id"), str::to_owned);
        let made = self.asks.ask(J::obj().with("do", "create").with("name", name).with("kind", word(kind, "id")).with("system", runs), SLOW.min(self.patience))?;
        self.tells(format!("{name} is there: {}, {}. moonship device start \"{name}\" starts it. ({})", word(kind, "name"), word(system, "name"), made.str("id").unwrap_or_default()));
        Ok(())
    }

    fn picture(&mut self, args: &[&str]) -> Result<(), String> {
        let full = args.contains(&"--full");
        let path = args.iter().find(|word| !word.starts_with("--")).map_or_else(
            || {
                let name = format!("moonship-device-{}-{}.png", std::process::id(), crate::chat::js::now_ms() as u64 % 1_000_000);
                std::env::temp_dir().join(name).to_string_lossy().into_owned()
            },
            |path| whole(path),
        );
        let asked = J::obj().with("do", "picture").with("points", !full);
        let told = self.it(if away().is_some() { asked.with("bytes", true) } else { asked.with("path", path.as_str()) })?;
        if let Some(bytes) = told.str("bytes") {
            let bytes = crate::resume::base64(bytes.as_bytes()).ok_or("The picture came broken.")?;
            std::fs::write(&path, bytes).map_err(|why| format!("{path} cannot be written: {why}"))?;
        }
        self.tells(format!("{path}  {}×{}", told.num("width").unwrap_or(0.), told.num("height").unwrap_or(0.)));
        Ok(())
    }

    /// What is on the screen: each thing that has a name or can be pressed.
    fn things(&mut self) -> Result<(Vec<Thing>, J), String> {
        let told = self.it(J::obj().with("do", "elements"))?;
        let (width, height) = (told.num("width").unwrap_or(0.), told.num("height").unwrap_or(0.));
        self.size = Some((width, height));
        let mut all: Vec<Thing> = told.arr("elements").iter().filter_map(|one| Thing::read(one, width, height)).collect();
        call_by_words(&mut all);
        Ok((all, told))
    }

    fn screen(&mut self, json: bool) -> Result<(), String> {
        let device = self.device()?;
        let (all, told) = self.things()?;
        if json {
            self.tells(told.pretty());
            return Ok(());
        }
        let (width, height) = self.size.unwrap_or_default();
        self.tells(format!("{}: {}, {}, {width}×{height} points", device.name, device.model, device.version));
        for one in all.iter().filter(|one| !one.bare) {
            let value = one.value.as_ref().map(|value| format!(" = {value:?}")).unwrap_or_default();
            let id = one.id.as_ref().map(|id| format!(" #{id}")).unwrap_or_default();
            self.tells(format!("{:.0},{:.0}  {} {:?}{value}{id}{}", one.x, one.y, one.role, one.label, if one.off { "  (off)" } else { "" }));
        }
        if all.iter().all(|one| one.bare) {
            self.tells("Nothing on it has a name. moonship device picture shows it.");
        }
        Ok(())
    }

    /// Where a place is that was given in points or by what is there.
    fn place(&mut self, words: &[&str]) -> Result<(f64, f64, String), String> {
        match words {
            [x, y] if x.trim_end_matches(',').parse::<f64>().is_ok() && y.parse::<f64>().is_ok() => {
                let (x, y): (f64, f64) = (x.trim_end_matches(',').parse().unwrap_or(0.), y.parse().unwrap_or(0.));
                let (width, height) = self.size()?;
                if x < 0. || y < 0. || x > width || y > height {
                    return Err(format!("{x},{y} is not on its screen, which is {width}×{height} points."));
                }
                Ok((x / width, y / height, format!("{x},{y}")))
            }
            [label] => {
                let all = self.things()?.0;
                let one = named(&all, label).ok_or_else(|| format!("“{label}” is not on its screen now. moonship device screen shows what is."))?;
                let (width, height) = self.size.unwrap_or((1., 1.));
                Ok((one.x / width, one.y / height, format!("{:?} at {:.0},{:.0}", one.label, one.x, one.y)))
            }
            _ => Err("Say a place as <x> <y>, or what is there as \"<label>\".".into()),
        }
    }

    fn size(&mut self) -> Result<(f64, f64), String> {
        if let Some(size) = self.size {
            return Ok(size);
        }
        let told = self.it(J::obj().with("do", "about"))?;
        let size = (told.num("width").unwrap_or(0.), told.num("height").unwrap_or(0.));
        if size.0 <= 0. || size.1 <= 0. {
            return Err("Its screen is off. moonship device press lock turns it on.".into());
        }
        self.size = Some(size);
        Ok(size)
    }

    fn finger(&mut self, phase: u32, x: f64, y: f64) -> Result<(), String> {
        let at = J::Arr(vec![J::Arr(vec![J::Num(0.), J::Num(phase.into()), J::Num(x), J::Num(y)])]);
        self.it(J::obj().with("do", "touch").with("at", at)).map(drop)
    }

    fn press(&mut self, place: &[&str], long: Duration, done: &str) -> Result<(), String> {
        let (x, y, what) = self.place(place)?;
        self.finger(0, x, y)?;
        std::thread::sleep(long);
        self.finger(2, x, y)?;
        self.tells(format!("{done} {what}."));
        Ok(())
    }

    fn swipe(&mut self, args: &[&str]) -> Result<(), String> {
        let (from, to) = match args {
            // The way the finger goes: what lies further down comes up.
            ["up"] => ((0.5, 0.75), (0.5, 0.25)),
            ["down"] => ((0.5, 0.25), (0.5, 0.75)),
            ["left"] => ((0.85, 0.5), (0.15, 0.5)),
            ["right"] => ((0.15, 0.5), (0.85, 0.5)),
            [x, y, tx, ty] => {
                let (from, to) = (self.place(&[x, y])?, self.place(&[tx, ty])?);
                ((from.0, from.1), (to.0, to.1))
            }
            _ => return Err("Say up, down, left or right, or <x> <y> <x> <y>.".into()),
        };
        self.finger(0, from.0, from.1)?;
        let (began, long) = (Instant::now(), Duration::from_millis(320));
        loop {
            let part = (began.elapsed().as_secs_f64() / long.as_secs_f64()).min(1.);
            // Slower towards its end, so that nothing runs on after it.
            let part = 1. - (1. - part).powi(3);
            self.finger(1, from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part)?;
            if part >= 1. {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        std::thread::sleep(Duration::from_millis(60));
        self.finger(2, to.0, to.1)
    }

    fn key(&mut self, word: &str) -> Result<(), String> {
        let mut all = Vec::new();
        for part in word.split('+') {
            let part = part.trim().to_lowercase();
            let mut letters = part.chars();
            let usage = match (letters.next(), letters.next()) {
                (Some(letter @ 'a'..='z'), None) => 4 + letter as u32 - 'a' as u32,
                (Some('0'), None) => 39,
                (Some(digit @ '1'..='9'), None) => 30 + digit as u32 - '1' as u32,
                _ => KEYS.iter().find(|(name, _)| *name == part).map(|(_, usage)| *usage).ok_or_else(|| format!("“{part}” is not a key. moonship device type writes text."))?,
            };
            all.push(usage);
        }
        for (usage, down) in all.iter().map(|usage| (*usage, true)).chain(all.iter().rev().map(|usage| (*usage, false))) {
            self.it(J::obj().with("do", "key").with("usage", u64::from(usage)).with("down", down))?;
            std::thread::sleep(Duration::from_millis(12));
        }
        Ok(())
    }

    fn wait(&mut self, label: &str, within: Duration) -> Result<(), String> {
        let until = Instant::now() + within;
        loop {
            // A screen that moves says nothing for a moment.
            let seen = self.things();
            if let Ok((all, _)) = &seen
                && let Some(one) = named(all, label)
            {
                self.tells(format!("{:?} is at {:.0},{:.0}.", one.label, one.x, one.y));
                return Ok(());
            }
            if Instant::now() > until {
                return Err(format!("“{label}” did not come to its screen within {} seconds.", within.as_secs_f64()));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    /// Writes what its screen shows into a film.
    fn record(&mut self, path: &Path, long: Option<Duration>) -> Result<(), String> {
        let device = self.device()?;
        if !device.state.runs() {
            return Err(format!("{} is off.", device.name));
        }
        // Ctrl-C ends the film, and not this command before the film is whole.
        let stopped = stops();
        self.asks.say(&J::obj().with("do", "watch").with("watch", 1u64).with("device", device.id.as_str()).with("as", "h264").with("edge", 1920u64).with("bits", 12_000_000u64))?;
        let (began, mut film, mut last) = (Instant::now(), None::<Film>, 0);
        let mut told_at = None;
        let long = long.unwrap_or(Duration::from_secs(1800));
        let failed = |why: std::io::Error| format!("{} cannot be written: {why}", path.display());
        while began.elapsed() < long && !stopped.load(std::sync::atomic::Ordering::Relaxed) {
            if !self.asks.comes(Duration::from_millis(100))? {
                continue;
            }
            match self.asks.reads()? {
                Said::Json(told) => match told.str("is") {
                    Some("screen") => {
                        let (width, height) = (told.num("width").unwrap_or(0.) as u32, told.num("height").unwrap_or(0.) as u32);
                        match &mut film {
                            Some(film) => film.turned(width, height),
                            None => film = Some(Film::new(path, width, height).map_err(failed)?),
                        }
                    }
                    Some("ended") => break,
                    Some("waits") if told.str("why") == Some("off") => break,
                    _ => {}
                },
                Said::Picture(_, picture) => {
                    if let (Some(film), Some(one)) = (&mut film, Encoded::unpack(&picture)) {
                        film.add(&one).map_err(failed)?;
                        self.asks.say(&J::obj().with("do", "ack").with("watch", 1u64).with("number", one.number))?;
                        last = one.micros;
                        told_at = Some(Instant::now());
                    }
                }
            }
        }
        match film {
            Some(film) if !film.is_empty() => {
                film.end(last + told_at.map_or(0, |at| at.elapsed().as_micros() as u64)).map_err(failed)?;
                self.tells(format!("{}  {:.1} seconds", path.display(), began.elapsed().as_secs_f64()));
                Ok(())
            }
            _ => {
                let _ = std::fs::remove_file(path);
                Err("Its screen showed nothing in that time.".into())
            }
        }
    }
}

/// Whether the person or the agent has ended what goes on: by Ctrl-C, or by
/// closing or answering its input.
fn stops() -> std::sync::Arc<std::sync::atomic::AtomicBool> {
    let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mine = stopped.clone();
    let mut signals = crate::sys::hear_the_end().ok();
    std::thread::spawn(move || {
        if let Some(signals) = &mut signals {
            let _ = signals.read(&mut [0]);
            mine.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    if std::io::stdin().is_terminal() {
        let mine = stopped.clone();
        std::thread::spawn(move || {
            let _ = std::io::stdin().read(&mut [0]);
            mine.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        eprintln!("Recording. Return or Ctrl-C ends it.");
    }
    stopped
}

fn seconds(args: &[&str]) -> Result<Option<Duration>, String> {
    match args {
        [] => Ok(None),
        ["--for", seconds] => seconds.parse::<f64>().ok().filter(|n| *n > 0. && *n <= 86_400.).map(|n| Some(Duration::from_secs_f64(n))).ok_or_else(|| "How many seconds?".into()),
        _ => Err("Say --for <seconds>.".into()),
    }
}

/// From where this command was run, as nobody else knows it.
fn whole(path: &str) -> String {
    std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path)).to_string_lossy().into_owned()
}

/// The computer that `--on` names before the command, where it is another one.
fn away() -> Option<&'static str> {
    crate::bridge::selected().map(|computer| computer.name.as_str())
}

/// A file for the device, which has to lie on the computer it runs on.
fn there(path: &str) -> Result<String, String> {
    match away() {
        Some(computer) if !path.starts_with('/') => Err(format!("The device runs on {computer}: say where the file is there, from / on.")),
        Some(_) => Ok(path.to_owned()),
        None => Ok(whole(path)),
    }
}

/// Something on the screen, with where its middle is.
struct Thing {
    role: String,
    label: String,
    value: Option<String>,
    id: Option<String>,
    x: f64,
    y: f64,
    /// How far it goes from its middle, across and down.
    half: (f64, f64),
    room: f64,
    off: bool,
    press: bool,
    /// Only something that others lie in, or the words on what is pressed: it
    /// can be found, and says nothing new to whoever reads what is there.
    bare: bool,
}

/// What can be pressed and has no name goes by the words on it, as a person
/// calls it, and those are not read out a second time. The smallest take
/// theirs first; what holds many things is no button.
fn call_by_words(all: &mut [Thing]) {
    let mut nameless: Vec<usize> = (0..all.len()).filter(|&at| all[at].press && all[at].label.is_empty()).collect();
    nameless.sort_by(|&a, &b| all[a].room.total_cmp(&all[b].room));
    for at in nameless {
        let (x, y, half, room) = (all[at].x, all[at].y, all[at].half, all[at].room);
        let on = |one: &Thing| !one.press && !one.bare && !one.label.is_empty() && one.room < room && (one.x - x).abs() <= half.0 && (one.y - y).abs() <= half.1;
        let words: Vec<usize> = (0..all.len()).filter(|&other| on(&all[other])).collect();
        if (1..=6).contains(&words.len()) {
            all[at].label = words.iter().map(|&other| all[other].label.as_str()).collect::<Vec<_>>().join(", ");
            words.into_iter().for_each(|other| all[other].bare = true);
        }
    }
}

impl Thing {
    fn read(told: &J, width: f64, height: f64) -> Option<Self> {
        // Without the marks that say which way it is written, which nobody
        // sees and nobody types.
        let mark = |c: &char| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
        let word = |key: &str| told.str(key).map(|word| word.chars().filter(mark).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")).filter(|word| !word.is_empty());
        let number = |key: &str| told.num(key).unwrap_or(0.);
        let (left, top) = (number("x"), number("y"));
        let (right, bottom) = (left + number("width"), top + number("height"));
        // As much of it as is in sight, and nothing that is not.
        let (l, t, r, b) = (left.max(0.), top.max(0.), right.min(width), bottom.min(height));
        let (label, value, id) = (word("label"), word("value"), word("id"));
        if r - l < 1. || b - t < 1. || label.is_none() && value.is_none() && id.is_none() && !told.flag("press") {
            return None;
        }
        let role = told.str("role").unwrap_or_default().to_owned();
        if told.num("depth") == Some(0.) {
            return None;
        }
        let press = told.flag("press");
        let bare = label.is_none() && value.is_none() && !press && (role.ends_with("Layout") || ["View", "ViewGroup", "ComposeView", "RecyclerView", "ScrollView", "Group", "Other"].contains(&role.as_str()));
        Some(Self { role, bare, label: label.unwrap_or_default(), value, id, x: ((l + r) / 2.).round(), y: ((t + b) / 2.).round(), half: ((r - l) / 2., (b - t) / 2.), room: (r - l) * (b - t), press, off: told.flag("off") })
    }
}

/// What somebody means by `label`: what is called exactly so, or by that
/// number, before what only has it within; and of several the smallest, which
/// lies within the others.
fn named<'a>(all: &'a [Thing], label: &str) -> Option<&'a Thing> {
    let wanted = label.trim().to_lowercase();
    let id = wanted.trim_start_matches('#').to_owned();
    let of = |is: &dyn Fn(&Thing) -> bool| all.iter().filter(|one| is(one)).min_by(|a, b| a.off.cmp(&b.off).then(a.room.total_cmp(&b.room)));
    of(&|one| one.label.to_lowercase() == wanted)
        .or_else(|| of(&|one| one.id.as_ref().is_some_and(|own| own.to_lowercase() == id)))
        .or_else(|| of(&|one| one.value.as_ref().is_some_and(|value| value.to_lowercase() == wanted)))
        .or_else(|| of(&|one| !wanted.is_empty() && one.label.to_lowercase().contains(&wanted)))
}

/// What it writes from now on, or what it wrote in the last seconds.
fn logs(on: Option<&str>, args: &[&str]) -> Result<(), String> {
    if let Some(computer) = away() {
        return Err(format!("What an app writes is read where its device runs: moonship --on {computer} open -- moonship device logs {}", args.join(" ")));
    }
    let (app, more) = match args {
        [app, more @ ..] if !app.starts_with("--") => (Some(*app), more),
        more => (None, more),
    };
    let (long, last) = match more {
        ["--last", more @ ..] => (None, seconds(&[&["--for"][..], more].concat()).map_err(|_| "Say --last <seconds>.")?),
        more => (seconds(more)?, None),
    };
    let device = Do::new(on, crate::cli::terminal(), SLOW)?.device()?;
    if device.state == State::Off {
        return Err(format!("{} is off.", device.name));
    }
    // Its Terminal goes by what it shows, and says so until there is any.
    if std::io::stdout().is_terminal() && last.is_none() {
        let of = app.unwrap_or(&device.name);
        print!("\x1b]2;{} logs\x07", of.replace(char::is_control, ""));
        eprintln!("\x1b[2mWhat {of} writes{} comes here. Ctrl-C ends it.\x1b[m", if app.is_some() { format!(" on {}", device.name) } else { String::new() });
    }
    super::logs::run(&device, app, long, last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(text: &str) -> Option<Thing> {
        Thing::read(&J::parse(text).unwrap(), 400., 800.)
    }

    #[test]
    fn what_is_meant_by_a_label_is_what_is_called_so_before_what_only_has_it_within() {
        let all: Vec<Thing> = [
            r#"{"role":"Button","label":"Continue with Mail","x":20,"y":500,"width":360,"height":50,"depth":3}"#,
            r#"{"role":"Cell","label":"Continue","x":0,"y":590,"width":400,"height":80,"depth":2}"#,
            r#"{"role":"Button","label":"Continue","id":"go","x":20,"y":600,"width":360,"height":50,"depth":3}"#,
            r#"{"role":"TextField","label":"Email","value":"a@b","x":20,"y":300,"width":360,"height":50,"depth":3}"#,
        ]
        .iter()
        .filter_map(|text| thing(text))
        .collect();
        let at = |label: &str| named(&all, label).map(|one| (one.x, one.y));
        assert_eq!(at("continue"), Some((200., 625.)));
        assert_eq!(at("with mail"), Some((200., 525.)));
        assert_eq!(at("#go"), Some((200., 625.)));
        assert_eq!(at("a@b"), Some((200., 325.)));
        assert_eq!(at("Cancel"), None);
    }

    #[test]
    fn what_is_not_in_sight_is_not_told_and_what_is_half_in_sight_is_touched_there() {
        assert!(thing(r#"{"label":"Below","x":0,"y":900,"width":100,"height":50,"depth":1}"#).is_none());
        assert!(thing(r#"{"role":"Group","x":0,"y":0,"width":100,"height":50,"depth":1}"#).is_none());
        assert_eq!(thing(r#"{"label":"Half","x":0,"y":780,"width":100,"height":100,"depth":1}"#).unwrap().y, 790.);
        assert_eq!(thing("{\"label\":\"\u{200e}moonship.dev\",\"x\":0,\"y\":0,\"width\":100,\"height\":50,\"depth\":1}").unwrap().label, "moonship.dev");
    }

    #[test]
    fn the_device_is_named_wherever_the_name_stands_but_an_app_keeps_its_own_words() {
        assert_eq!(on(&["--on", "Work", "tap", "Go"]), Ok((Some("Work"), vec!["tap", "Go"])));
        assert_eq!(on(&["picture", "--on", "Work", "a.png"]), Ok((Some("Work"), vec!["picture", "a.png"])));
        assert_eq!(on(&["open", "https://a", "--on", "Work"]), Ok((Some("Work"), vec!["open", "https://a"])));
        assert_eq!(on(&["launch", "dev.me", "-x", "--on", "1", "-y"]), Ok((None, vec!["launch", "dev.me", "-x", "--on", "1", "-y"])));
        assert_eq!(on(&["launch", "dev.me", "-x", "--on", "Work"]), Ok((Some("Work"), vec!["launch", "dev.me", "-x"])));
        assert!(on(&["screen", "--on"]).is_err());
    }

    #[test]
    fn what_only_holds_others_is_found_by_its_id_and_not_read_out() {
        let held = |press: bool| thing(&format!(r#"{{"role":"FrameLayout","id":"content","press":{press},"x":0,"y":0,"width":100,"height":50,"depth":1}}"#)).unwrap();
        assert!(held(false).bare && !held(true).bare);
        assert!(named(&[held(false)], "#content").is_some());
        assert!(!thing(r#"{"role":"FrameLayout","label":"Phone","x":0,"y":0,"width":100,"height":50,"depth":1}"#).unwrap().bare);
    }

    #[test]
    fn what_is_pressed_and_has_no_name_goes_by_the_words_on_it() {
        let one = |label: &str, press: bool, x: u32, y: u32, width: u32, height: u32| thing(&format!(r#"{{"role":"View","label":"{label}","press":{press},"x":{x},"y":{y},"width":{width},"height":{height},"depth":1}}"#));
        let mut all: Vec<Thing> = [
            one("", true, 0, 0, 400, 800),
            one("", true, 20, 100, 360, 60),
            one("Find computers", false, 40, 105, 200, 20),
            one("Local network", false, 40, 130, 200, 20),
            one("", true, 340, 20, 40, 40),
            one("Moonship", false, 100, 300, 200, 40),
        ]
        .into_iter()
        .flatten()
        .collect();
        call_by_words(&mut all);
        let told: Vec<(&str, bool)> = all.iter().map(|one| (one.label.as_str(), one.bare)).collect();
        assert_eq!(told, [("Moonship", false), ("Find computers, Local network", false), ("Find computers", true), ("Local network", true), ("", false), ("Moonship", true)]);
    }

    #[test]
    fn how_long_is_said_in_seconds() {
        assert_eq!(seconds(&["--for", "2.5"]), Ok(Some(Duration::from_millis(2500))));
        assert_eq!(seconds(&[]), Ok(None));
        assert!(seconds(&["--for", "-1"]).is_err() && seconds(&["5"]).is_err());
    }
}
