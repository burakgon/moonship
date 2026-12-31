//! The menus of the devices, what their items do, what is asked before one is
//! emptied or deleted, and what came of all that was asked.
use super::pages::{App, Apps, New, Page};
use super::*;
use crate::app::question::{Question, Tone, Words};
use crate::app::window::confirm::Matter;
use crate::app::window::menu::{Menu, Offer};
use crate::app::text_field::TextField;

/// Where a file that was kept is shown, from the words that say so.
const KEPT: isize = 1 << 26;

/// What an item of a menu here does.
#[derive(Clone)]
pub(in crate::app::window) enum Do {
    Show(String),
    All,
    /// Something is asked of a device: with these words where it is done, or
    /// none.
    Ask(J, &'static str),
    Turn(J),
    /// One of its settings, which the menu ticks from then on.
    Set(String, &'static str, String),
    Say(J),
    Form(String, forms::Of, String),
    /// An app is chosen among this computer's files.
    Install(String),
    Apps(String),
    Picture { of: String, keeps: bool },
    Film(String),
    Logs(String, Option<String>),
    Copy(String),
    Grave(Grave),
    Kind(String),
    Version(String),
}

/// What cannot be taken back.
#[derive(Clone)]
pub(in crate::app::window) enum Grave {
    Erase(String),
    Delete(String),
    Uninstall { device: String, app: String, name: String },
}

/// Places that a person looks for first.
const PLACES: [(&str, f64, f64); 7] = [
    ("Istanbul", 41.0082, 28.9784),
    ("London", 51.5074, -0.1278),
    ("Berlin", 52.52, 13.405),
    ("New York", 40.7128, -74.006),
    ("San Francisco", 37.7749, -122.4194),
    ("Tokyo", 35.6762, 139.6503),
    ("Sydney", -33.8688, 151.2093),
];

const SIZES: [(&str, &str); 9] = [
    ("Small", "small"),
    ("Medium", "medium"),
    ("Large", "large"),
    ("Extra Large", "extra-large"),
    ("2× Extra Large", "extra-extra-large"),
    ("3× Extra Large", "extra-extra-extra-large"),
    ("Accessibility Medium", "accessibility-medium"),
    ("Accessibility Extra Large", "accessibility-extra-large"),
    ("Largest", "accessibility-extra-extra-extra-large"),
];

/// Of these an Android has one step each.
const ANDROID_SIZES: [(&str, &str); 7] = [
    ("Small", "small"),
    ("Default", "large"),
    ("Large", "extra-large"),
    ("Larger", "extra-extra-large"),
    ("Very Large", "extra-extra-extra-large"),
    ("Huge", "accessibility-extra-large"),
    ("Largest", "accessibility-extra-extra-extra-large"),
];

const APPLES: [(&str, &str); 9] = [
    ("Photos", "photos"),
    ("Add to Photos", "photos-add"),
    ("Microphone", "microphone"),
    ("Location While Using", "location"),
    ("Location Always", "location-always"),
    ("Contacts", "contacts"),
    ("Calendar", "calendar"),
    ("Reminders", "reminders"),
    ("Motion & Fitness", "motion"),
];

const ANDROIDS: [(&str, &str); 9] = [
    ("Notifications", "notifications"),
    ("Camera", "camera"),
    ("Microphone", "microphone"),
    ("Location While Using", "location"),
    ("Location Always", "location-always"),
    ("Photos and Videos", "photos"),
    ("Contacts", "contacts"),
    ("Calendar", "calendar"),
    ("Phone", "phone"),
];

/// What can go into a device's photos.
const MEDIA: [&str; 10] = ["png", "jpg", "jpeg", "heic", "gif", "webp", "mp4", "mov", "m4v", "webm"];

fn told(what: &str, device: &str) -> J {
    J::obj().with("do", what).with("device", device)
}

/// A name for a file made now: the device and the time, as the system names
/// its own pictures of the screen.
fn named(device: &str, ending: &str) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let here = (now as i64 + crate::sys::utc_offset(now)).max(0) as u64;
    let (year, month, day) = crate::crash::civil(here / 86_400);
    let (hour, minute, second) = (here / 3600 % 24, here / 60 % 60, here % 60);
    let device: String = device.chars().map(|one| if matches!(one, '/' | ':' | '\\') || one.is_control() { ' ' } else { one }).collect();
    format!("{} {year}-{month:02}-{day:02} at {hour:02}.{minute:02}.{second:02}.{ending}", device.trim())
}

/// Where pictures and films go: with what a person downloads.
fn downloads() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let folder = home.join("Downloads");
    if folder.is_dir() { folder } else { home }
}

impl Devices {
    /// Asks once what a new device can be, and again where that failed.
    fn asks_kinds(&mut self) {
        if self.kinds.as_ref().is_none_or(Result::is_err) && !self.side.asks_for(&Asked::Kinds) {
            self.kinds = None;
            self.side.ask(J::obj().with("do", "kinds"), Asked::Kinds);
        }
    }

    fn set(&self, id: &str, what: &str) -> Option<&J> {
        self.settings.get(id)?.get(what)
    }

    fn more_menu(&self, device: &Device, films: bool) -> Menu {
        let id = device.id.as_str();
        let on = device.state.runs();
        let ios = device.system == System::Ios;
        let mut menu = Menu::new();
        menu.caption(&device.name);
        if on {
            menu.paste();
            menu.add("Open a Link…", Offer::Device(Do::Form(id.into(), forms::Of::Link, String::new())));
            menu.add("Install an App…", Offer::Device(Do::Install(id.into())));
            menu.add("Apps…", Offer::Device(Do::Apps(id.into())));
            if !ios {
                menu.add("Send a Notification…", Offer::Device(Do::Form(id.into(), forms::Of::Push(String::new()), device.name.clone())));
            }
            menu.rule();
            menu.add("Save Picture", Offer::Device(Do::Picture { of: id.into(), keeps: true }));
            menu.add("Copy Picture", Offer::Device(Do::Picture { of: id.into(), keeps: false }));
            menu.add(if films { "Stop Recording" } else { "Record the Screen" }, Offer::Device(Do::Film(id.into())));
            menu.add("Logs in a Terminal", Offer::Device(Do::Logs(id.into(), None)));
            menu.rule();
            // A watch is always dark, has a crown for its buttons and no
            // keyboard of its own.
            if device.form == Form::Watch {
                menu.sub("Location", self.places(device));
            } else {
                menu.sub("Press", self.presses(device));
                menu.sub("Display", self.display(device));
                menu.sub("Location", self.places(device));
                menu.sub(if ios { "Face ID" } else { "Fingerprint" }, self.faces(device));
                menu.choose("On-Screen Keyboard", self.set(id, "keyboard") == Some(&J::Bool(true)), Offer::Device(Do::Set(id.into(), "keyboard", String::new())));
            }
            menu.add("Memory Warning", Offer::Device(Do::Ask(told("memory", id), "The device was told that it is short of memory")));
            menu.rule();
        }
        self.ends(&mut menu, device);
        menu
    }

    /// How it begins and ends, and what empties it.
    fn ends(&self, menu: &mut Menu, device: &Device) {
        let id = device.id.as_str();
        if device.state == State::Off {
            menu.add("Start", Offer::Device(Do::Show(id.into())));
            if device.broken.is_some() {
                menu.off();
            }
        } else {
            menu.add("Restart", Offer::Device(Do::Ask(told("restart", id), "")));
            menu.add("Shut Down", Offer::Device(Do::Ask(told("stop", id), "")));
        }
        menu.add(if device.system == System::Ios { "Erase All Content…" } else { "Wipe Data…" }, Offer::Device(Do::Grave(Grave::Erase(id.into()))));
        menu.danger();
    }

    fn presses(&self, device: &Device) -> Menu {
        let mut menu = Menu::new();
        let press = |button: &str| Offer::Device(Do::Say(told("press", &device.id).with("button", button)));
        let turn = |to: &str| Offer::Device(Do::Turn(told("turn", &device.id).with("to", to)));
        menu.add(if device.system == System::Ios { "App Switcher" } else { "Recent Apps" }, press("switcher"));
        menu.add("Lock", press("lock"));
        menu.add("Volume Up", press("volumeup"));
        menu.add("Volume Down", press("volumedown"));
        menu.rule();
        menu.add("Rotate Left", turn("left"));
        menu.add("Rotate Right", turn("right"));
        menu.add("Shake", Offer::Device(Do::Ask(told("shake", &device.id), "")));
        menu
    }

    fn display(&self, device: &Device) -> Menu {
        let id = device.id.as_str();
        let mut menu = Menu::new();
        let look = self.set(id, "appearance").and_then(J::as_str);
        for (words, value) in [("Light", "light"), ("Dark", "dark")] {
            menu.choose(words, look == Some(value), Offer::Device(Do::Set(id.into(), "appearance", value.into())));
        }
        menu.rule();
        let mut sizes = Menu::new();
        let size = self.set(id, "text").and_then(J::as_str);
        for (words, value) in if device.system == System::Ios { &SIZES[..] } else { &ANDROID_SIZES[..] } {
            sizes.choose(*words, size == Some(value), Offer::Device(Do::Set(id.into(), "text", (*value).into())));
        }
        menu.sub("Text Size", sizes);
        let all: &[(&str, &'static str)] = match device.system {
            System::Ios => &[("Increase Contrast", "contrast")],
            System::Android => &[("High Contrast Text", "contrast"), ("Bold Text", "bold"), ("No Animations", "motion"), ("Slow Animations", "slow"), ("Show Touches", "touches"), ("Layout Bounds", "layout"), ("Airplane Mode", "airplane")],
        };
        for (words, what) in all {
            // Pressed it is the other way.
            menu.choose(*words, self.set(id, what) == Some(&J::Bool(true)), Offer::Device(Do::Set(id.into(), what, String::new())));
        }
        menu.rule();
        menu.choose("Clean Status Bar (9:41)", self.set(id, "clock") == Some(&J::Bool(true)), Offer::Device(Do::Set(id.into(), "clock", String::new())));
        menu
    }

    fn places(&self, device: &Device) -> Menu {
        let mut menu = Menu::new();
        for (name, north, east) in PLACES {
            menu.add(name, Offer::Device(Do::Ask(told("location", &device.id).with("north", north).with("east", east), "The location is set")));
        }
        menu.rule();
        menu.add("Another Place…", Offer::Device(Do::Form(device.id.clone(), forms::Of::Place, String::new())));
        menu.add("Back to Its Own", Offer::Device(Do::Ask(told("location", &device.id), "")));
        menu
    }

    fn faces(&self, device: &Device) -> Menu {
        let mut menu = Menu::new();
        let known = |fits: &str| Offer::Device(Do::Ask(told("face", &device.id).with("fits", fits), ""));
        let (yes, no) = if device.system == System::Ios { ("Matching Face", "Another Face") } else { ("Known Finger", "Unknown Finger") };
        menu.add(yes, known("yes"));
        menu.add(no, known("no"));
        menu
    }

    fn row_menu(&self, device: &Device) -> Menu {
        let id = device.id.as_str();
        let mut menu = Menu::new();
        menu.caption(&device.name);
        if device.state != State::Off {
            menu.add("Show", Offer::Device(Do::Show(id.into())));
            menu.add("Apps…", Offer::Device(Do::Apps(id.into())));
            menu.rule();
        }
        self.ends(&mut menu, device);
        menu.rule();
        menu.add("Rename…", Offer::Device(Do::Form(id.into(), forms::Of::Rename, String::new())));
        menu.add(if device.system == System::Ios { "Copy Identifier" } else { "Copy Name" }, Offer::Device(Do::Copy(id.strip_prefix("avd:").unwrap_or(id).to_owned())));
        menu.add("Delete…", Offer::Device(Do::Grave(Grave::Delete(id.into()))));
        menu.danger();
        menu
    }

    fn app_menu(&self, device: &Device, app: &App) -> Menu {
        let id = device.id.as_str();
        let mut menu = Menu::new();
        menu.caption(&app.name);
        let ask = |what: &str, words: &'static str| Offer::Device(Do::Ask(told(what, id).with("app", app.id.as_str()), words));
        menu.add("Open", ask("launch", ""));
        menu.add("Stop", ask("end", ""));
        menu.add("Logs in a Terminal", Offer::Device(Do::Logs(id.into(), Some(app.id.clone()))));
        if device.system == System::Ios {
            menu.add("Send a Notification…", Offer::Device(Do::Form(id.into(), forms::Of::Push(app.id.clone()), app.name.clone())));
        }
        let mut all = Menu::new();
        for (words, what) in if device.system == System::Ios { APPLES } else { ANDROIDS } {
            let mut one = Menu::new();
            for (words, allow) in [("Allow", "yes"), ("Do Not Allow", "no"), ("Ask Again", "ask")] {
                one.add(words, Offer::Device(Do::Ask(told("permission", id).with("app", app.id.as_str()).with("what", what).with("allow", allow), "The app may need to be opened again")));
            }
            all.sub(words, one);
        }
        menu.sub("Permissions", all);
        menu.add("Copy Identifier", Offer::Device(Do::Copy(app.id.clone())));
        if !app.systems {
            menu.rule();
            menu.add("Uninstall…", Offer::Device(Do::Grave(Grave::Uninstall { device: id.into(), app: app.id.clone(), name: app.name.clone() })));
            menu.danger();
        }
        menu
    }
}

impl Viewer {
    /// The menu of the device in front: under its button, or where its screen
    /// was pressed.
    pub(super) fn device_menu(&mut self, view: View, under: Option<Rect>) {
        // Paste is the keyboard's, which goes to the device then.
        self.device_takes();
        let d = &mut self.devices;
        let Some(device) = d.front().cloned() else { return };
        let menu = d.more_menu(&device, d.films.contains_key(&device.id));
        d.asks_settings(&device);
        self.offer_at(view, menu, under);
        if let Some(under) = under {
            self.menu_over(under);
        }
    }

    pub(super) fn device_row_menu(&mut self, view: View, id: &str, under: Option<Rect>) {
        let Some(menu) = self.devices.side.device(id).map(|device| self.devices.row_menu(device)) else { return };
        self.offer_at(view, menu, under);
        if let Some(under) = under {
            self.menu_to_end(under);
        }
    }

    pub(super) fn device_app_menu(&mut self, view: View, app: &str, under: Option<Rect>) {
        let d = &self.devices;
        let Page::Apps(Apps { device, list: Some(Ok(list)) }) = &d.page else { return };
        let (Some(device), Some(app)) = (d.side.device(device), list.iter().find(|one| one.id == app)) else { return };
        let menu = d.app_menu(device, app);
        self.offer_at(view, menu, under);
        if let Some(under) = under {
            self.menu_to_end(under);
        }
    }

    /// The devices that the head has no room for.
    pub(super) fn devices_rest_menu(&mut self, view: View, under: Rect) {
        let d = &self.devices;
        let mut menu = Menu::new();
        for one in d.chips() {
            menu.choose(one.name.clone(), Some(&one.id) == d.front.as_ref(), Offer::Device(Do::Show(one.id.clone())));
            menu.icon(sign(one.form));
            menu.key(&one.version);
        }
        menu.rule();
        menu.add("All Devices", Offer::Device(Do::All));
        self.offer_at(view, menu, Some(under));
        self.menu_to_end(under);
    }

    pub(super) fn device_kinds_menu(&mut self, view: View, versions: bool, under: Rect) {
        let d = &self.devices;
        let Page::New(new) = &d.page else { return };
        let kinds = d.kinds.as_ref();
        let mut menu = Menu::new();
        if versions {
            for (id, name) in new.versions(kinds) {
                menu.choose(name, Some(id) == new.version.as_deref(), Offer::Device(Do::Version(id.to_owned())));
            }
        } else {
            let all = new.kinds(kinds);
            let mut families: Vec<&str> = Vec::new();
            for (_, _, family) in &all {
                if !families.contains(family) {
                    families.push(family);
                }
            }
            for family in &families {
                if families.len() > 1 {
                    menu.rule();
                    menu.heading(match *family {
                        "phone" => "Phones",
                        "foldable" => "Foldables",
                        "tablet" => "Tablets",
                        "watch" => "Watches",
                        "tv" => "Televisions",
                        other => other,
                    });
                }
                for (id, name, _) in all.iter().filter(|(_, _, of)| of == family) {
                    menu.choose(*name, Some(*id) == new.kind.as_deref(), Offer::Device(Do::Kind((*id).to_owned())));
                }
            }
        }
        self.offer_at(view, menu, Some(under));
    }

    /// Does what an item of these menus says.
    pub(in crate::app::window) fn device_do(&mut self, view: View, what: Do) {
        match what {
            Do::Show(id) => self.start_device(view, &id),
            Do::All => self.all_devices(view),
            Do::Ask(told, words) => {
                let opens = told.str("do") == Some("launch");
                let device = told.str("device").unwrap_or_default().to_owned();
                self.devices.side.ask(told, if words.is_empty() { Asked::Quiet } else { Asked::Told(words.into()) });
                if opens {
                    self.show_device(view, &device);
                }
            }
            Do::Turn(told) => self.devices.side.ask(told, Asked::Turned),
            Do::Say(told) => self.devices.side.say(&told),
            Do::Set(id, what, value) => self.set_device(view, &id, what, value),
            Do::Form(id, of, app) => {
                let Some(device) = self.devices.side.device(&id).cloned() else { return };
                self.device_lets_go();
                self.show_device(view, &id);
                let d = &mut self.devices;
                (d.slip, d.keys) = (Some(Slip::new(of, &device, &app)), Keys::Field);
            }
            Do::Install(id) => {
                let Some(device) = self.devices.side.device(&id).cloned() else { return };
                if self.devices.side.remote() {
                    return self.device_do(view, Do::Form(id, forms::Of::Install, String::new()));
                }
                let says = format!("Choose {} to install on {}.", if device.system == System::Ios { "an app built for the simulator (.app)" } else { "an app (.apk)" }, device.name);
                match view.choose_files(&says, "Install", false) {
                    Ok(()) => self.devices.chooses = Some(id),
                    Err(why) => self.toast_failed(view, format!("A file could not be chosen: {why}")),
                }
            }
            Do::Apps(id) => {
                self.device_lets_go();
                let d = &mut self.devices;
                let told = d.side.tell("apps", &id);
                d.side.ask(told, Asked::Apps(id.clone()));
                (d.page, d.offset, d.slip) = (Page::Apps(Apps { device: id, list: None }), 0., None);
            }
            Do::Picture { of, keeps } => self.device_picture(view, &of, keeps),
            Do::Film(id) => self.device_film(view, &id),
            Do::Logs(id, app) => self.device_logs(view, &id, app),
            Do::Copy(text) => self.copy_and_say(view, &text),
            Do::Grave(grave) => self.ask_grave(view, grave),
            Do::Kind(id) => {
                if let Page::New(new) = &mut self.devices.page {
                    new.kind = Some(id);
                }
                self.settle_new_device();
            }
            Do::Version(id) => {
                if let Page::New(new) = &mut self.devices.page {
                    new.version = Some(id);
                }
                self.settle_new_device();
            }
        }
        view.request_frame();
    }

    fn settle_new_device(&mut self) {
        let d = &mut self.devices;
        let taken: Vec<String> = d.side.list.iter().map(|one| one.name.clone()).collect();
        if let Page::New(new) = &mut d.page {
            new.settles(d.kinds.as_ref(), &taken);
        }
    }

    /// Shows a device, and starts it where it is off.
    pub(super) fn start_device(&mut self, view: View, id: &str) {
        let Some(device) = self.devices.side.device(id).cloned() else { return };
        self.show_device(view, id);
        if device.state == State::Off && device.broken.is_none() {
            let told = told("start", id);
            self.devices.side.ask(told, Asked::Quiet);
        }
    }

    pub(super) fn all_devices(&mut self, view: View) {
        self.device_lets_go();
        let d = &mut self.devices;
        // Pressed again it goes back to the one in front.
        d.page = if matches!(d.page, Page::All) && d.front.is_some() { Page::Screen } else { Page::All };
        (d.offset, d.slip) = (0., None);
        // What a new one can be is looked up meanwhile.
        d.asks_kinds();
        view.request_frame();
    }

    pub(super) fn new_device(&mut self, view: View, system: System) {
        self.device_lets_go();
        let d = &mut self.devices;
        d.page = Page::New(Box::new(New { system, version: None, kind: None, name: TextField::default(), named: false, busy: false, failed: None }));
        d.keys = Keys::Field;
        d.asks_kinds();
        self.settle_new_device();
        view.request_frame();
    }

    /// Makes the device that the page of a new one says.
    pub(super) fn make_device(&mut self, view: View) {
        let d = &mut self.devices;
        let Page::New(new) = &mut d.page else { return };
        let (Some(kind), name) = (new.kind.clone(), new.name.value.trim().to_owned()) else { return };
        if new.busy || name.is_empty() {
            return;
        }
        (new.busy, new.failed) = (true, None);
        let mut told = J::obj().with("do", "create").with("name", name).with("kind", kind);
        if let Some(system) = new.runs(d.kinds.as_ref()) {
            told.set("system", system);
        }
        d.side.ask(told, Asked::Created);
        view.request_frame();
    }

    fn set_device(&mut self, view: View, id: &str, what: &'static str, value: String) {
        let d = &mut self.devices;
        let now = d.set(id, what) == Some(&J::Bool(true));
        let (told, holds) = match what {
            "keyboard" => (told("keyboard", id).with("on", !now), J::Bool(!now)),
            "clock" => (told("set", id).with("what", what).with("value", if now { "real" } else { "demo" }), J::Bool(!now)),
            _ if value.is_empty() => (told("set", id).with("what", what).with("value", if now { "off" } else { "on" }), J::Bool(!now)),
            _ => (told("set", id).with("what", what).with("value", value.as_str()), J::from(value)),
        };
        // It is ticked at once, and as the device says a moment later.
        d.settings.entry(id.to_owned()).or_insert_with(J::obj).set(what, holds);
        d.side.ask(told, Asked::Quiet);
        if let Some(device) = d.side.device(id).cloned() {
            d.asks_settings(&device);
        }
        view.request_frame();
    }

    pub(super) fn device_picture(&mut self, view: View, id: &str, keeps: bool) {
        let Some(name) = self.devices.side.device(id).map(|one| one.name.clone()) else { return };
        let name = named(&name, "png");
        let path = if keeps { downloads().join(&name) } else { std::env::temp_dir().join(format!("moonship-{}", name.replace(' ', "-"))) };
        let mut told = told("picture", id).with("type", "png");
        if self.devices.side.remote() {
            // Its bytes come along: that path is no place there.
            told.set("bytes", true);
        } else {
            told.set("path", path.to_string_lossy().into_owned());
        }
        self.devices.side.ask(told, Asked::Picture { path, keeps });
        view.request_frame();
    }

    pub(super) fn device_film(&mut self, view: View, id: &str) {
        if self.devices.films.contains_key(id) {
            return self.end_film(view, id);
        }
        let Some(name) = self.devices.side.device(id).map(|one| one.name.clone()) else { return };
        let watch = self.devices.side.films(id, &downloads().join(named(&name, "mp4")));
        self.devices.films.insert(id.to_owned(), Films { watch, since: Instant::now() });
        view.request_frame();
    }

    fn device_logs(&mut self, view: View, id: &str, app: Option<String>) {
        // By a shell: what is opened as Moonship itself passes for a chat, and
        // these are a tab like any program's.
        let mut argv: Vec<String> = ["/bin/sh", "-c", "exec \"$0\" \"$@\"", "moonship", "device", "--on", id, "logs"].map(str::to_owned).into();
        argv.extend(app);
        let (_, start, env) = self.connection.shell(&self.settings);
        let workspace = self.bar.as_ref().and_then(|bar| bar.tabs_go_to().cloned());
        if let Some(request) = self.agent_request(workspace, argv, start, env) {
            self.set_aside();
            self.start_terminal(view, request, Some("Device Logs"));
        }
    }

    fn ask_grave(&mut self, view: View, grave: Grave) {
        let words = Words { card: "device card", cancel: "cancel", accept: "device-accept" };
        let device = |id: &str| self.devices.side.device(id);
        let (title, line, accept) = match &grave {
            Grave::Erase(id) => {
                let Some(one) = device(id) else { return };
                (format!("Erase {}?", one.name), "Its apps, their data and its settings are deleted. It is as new then.".to_owned(), "Erase")
            }
            Grave::Delete(id) => {
                let Some(one) = device(id) else { return };
                (format!("Delete {}?", one.name), format!("The {} and all that is on it are deleted from this computer.", if one.system == System::Ios { "simulator" } else { "emulator" }), "Delete")
            }
            Grave::Uninstall { device: id, name, .. } => {
                let Some(one) = device(id) else { return };
                (format!("Uninstall {name}?"), format!("The app and its data are deleted from {}.", one.name), "Uninstall")
            }
        };
        self.device_lets_go();
        self.ask(view, Matter::Device(grave), Question::new(words, title, vec![(Tone::Lost, line)], accept));
    }

    pub(in crate::app::window) fn grave_answered(&mut self, view: View, grave: Grave) {
        let d = &mut self.devices;
        match grave {
            Grave::Erase(id) => d.side.ask(told("erase", &id), Asked::Told("The device is as new".into())),
            Grave::Delete(id) => {
                d.chosen.retain(|_, one| *one != id);
                d.side.ask(told("delete", &id), Asked::Quiet);
            }
            Grave::Uninstall { device, app, .. } => {
                d.side.ask(told("uninstall", &device).with("app", app), Asked::Uninstalled(device));
            }
        }
        view.request_frame();
    }

    /// A file for a device: from the files chosen, or dropped on it.
    pub(super) fn give_device_file(&mut self, view: View, device: &Device, path: &str) {
        let name = path.rsplit('/').next().unwrap_or(path);
        if self.devices.side.remote() {
            return self.toast_failed(view, format!("{name} is on this computer, and {} is on another one. Copy it there first.", device.name));
        }
        let ending = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
        let (what, words) = match (ending.as_str(), device.system) {
            ("app", System::Ios) | ("apk", System::Android) => ("install", format!("{name} is installed")),
            (ending, _) if MEDIA.contains(&ending) => ("media", format!("{name} is in its photos")),
            ("ipa", System::Ios) => return self.toast_failed(view, "A simulator takes an .app that was built for it, and no .ipa."),
            _ => return self.toast_failed(view, format!("{name} is neither an app for {} nor a picture or a film.", device.name)),
        };
        let told = told(what, &device.id).with("path", path);
        self.devices.side.ask(told, Asked::Told(words));
        view.request_frame();
    }

    /// A picture or a film is there: with the way to it.
    pub(super) fn device_kept(&mut self, view: View, words: &str, path: &Path) {
        self.devices.kept = Some(path.to_owned());
        self.toast(view, Some(Icon::Picture), words, Some((if cfg!(target_os = "macos") { "Show in Finder" } else { "Show" }, KEPT)));
    }

    /// Whether an event is the press on what `device_kept` said.
    pub(super) fn shows_kept(&mut self, event: &Event) -> bool {
        if !matches!(event, Event::Command(number) if *number == KEPT) {
            return false;
        }
        if let Some(path) = self.devices.kept.clone() {
            self.reveal(&path.to_string_lossy());
        }
        true
    }

    pub(super) fn device_answers(&mut self, view: View, asked: Asked, answer: Result<J, String>) {
        let d = &mut self.devices;
        match (asked, answer) {
            (Asked::Settings(id), Ok(told)) => {
                let known = d.settings.entry(id.clone()).or_insert_with(J::obj);
                let before = known.clone();
                for (key, value) in told.members().iter().filter(|(key, _)| !matches!(key.as_str(), "answer" | "ask" | "is")) {
                    known.set(key, value.clone());
                }
                // The menu that is open has its ticks as they are.
                if *known != before && self.offers_device(&id) {
                    self.device_menu(view, self.menu_opener());
                }
            }
            (Asked::Settings(_), Err(_)) => {}
            (Asked::Apps(of), told) => {
                if let Page::Apps(Apps { device, list }) = &mut d.page
                    && *device == of
                {
                    *list = Some(told.map(|told| App::read(&told)));
                }
            }
            (Asked::Uninstalled(of), Ok(_)) => {
                let told = d.side.tell("apps", &of);
                d.side.ask(told, Asked::Apps(of));
            }
            (Asked::Kinds, told) => {
                d.kinds = Some(told);
                self.settle_new_device();
            }
            (Asked::Created, Ok(told)) => {
                let id = told.str("id").unwrap_or_default().to_owned();
                // The list has it a moment later: it is in front then.
                let of = self.workspace_for_devices();
                let d = &mut self.devices;
                d.chosen.insert(of, id.clone());
                (d.page, d.keys) = (Page::Screen, Keys::Nobody);
                let told = self.devices.side.tell("start", &id);
                self.devices.side.ask(told, Asked::Quiet);
            }
            (Asked::Created, Err(why)) => match &mut d.page {
                Page::New(new) => (new.busy, new.failed) = (false, Some(why)),
                _ => self.toast_failed(view, why),
            },
            (Asked::Picture { path, keeps }, Ok(told)) => {
                let bytes = match told.str("bytes") {
                    Some(bytes) => crate::resume::base64(bytes.as_bytes()).ok_or("The picture came broken."),
                    None if keeps => return self.device_kept(view, "Picture saved in Downloads", &path),
                    None => std::fs::read(&path).map_err(|_| "The picture cannot be read.").inspect(|_| drop(std::fs::remove_file(&path))),
                };
                match bytes {
                    Ok(bytes) if keeps => match std::fs::write(&path, bytes) {
                        Ok(()) => self.device_kept(view, "Picture saved in Downloads", &path),
                        Err(why) => self.toast_failed(view, format!("The picture could not be saved: {why}")),
                    },
                    Ok(bytes) => self.say_copied(view, view.set_pasteboard_picture(&bytes)),
                    Err(why) => self.toast_failed(view, why),
                }
            }
            (Asked::Pasted(id), Ok(_)) => d.pastes_there(&id),
            (Asked::Copied, Ok(told)) => {
                if let Some(text) = told.str("text").filter(|text| !text.is_empty()) {
                    self.copy_and_say(view, text);
                }
            }
            (Asked::Slip, Ok(_)) => {
                d.slip = None;
                self.device_takes();
            }
            (Asked::Slip, Err(why)) => {
                if let Some(slip) = &mut d.slip {
                    (slip.busy, slip.failed) = (false, Some(why));
                } else {
                    self.toast_failed(view, why);
                }
            }
            (Asked::Told(words), Ok(_)) => self.toast(view, Some(Icon::Check), words, None),
            (Asked::Turned, Ok(told)) if told.flag("stays") => self.toast(view, None, "What is open on the device does not turn with it", None),
            (Asked::Turned | Asked::Quiet, Ok(_)) => {}
            (_, Err(why)) => self.toast_failed(view, why),
        }
        view.request_frame();
    }

    /// Whether the menu of a device is open.
    fn offers_device(&self, id: &str) -> bool {
        self.devices.front.as_deref() == Some(id) && self.menu_is_of(|offer| matches!(offer, Offer::Device(Do::Install(of)) if of == id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_named_after_its_device_and_the_time() {
        let name = named("My: iPhone/17", "png");
        assert!(name.starts_with("My  iPhone 17 20") && name.ends_with(".png") && name.contains(" at "), "{name}");
    }
}
