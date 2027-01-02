//! A running emulator: how it is found, and what goes to it and comes from
//! it.
use super::super::device::{Device, State, raw};
use super::super::keep::Event;
use super::super::tool;
use super::grpc::Channel;
use super::proto::{Message, Read};
use super::sdk::{self, Sdk};
use super::token::Signer;
use crate::sys;
use crate::sys::Waits as _;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const QUICK: Duration = Duration::from_secs(5);
/// A begun one that never says that it is up is taken for it after so long.
const UP: Duration = Duration::from_secs(120);
/// Room for the largest picture of any device, unfolded and on its side. Only
/// as much of the file is there as was written into.
const LARGEST: u64 = 96 << 20;
/// How the name of such a file begins; the number of its process is next.
const PICTURE: &str = "moonship-";

/// One that runs, as it says itself in a file of the folder below.
pub struct Found {
    pub name: String,
    pub pid: u32,
    /// The port of its console, which is also in the name adb has for it.
    pub console: u16,
    pub folder: Option<PathBuf>,
    pub booted: bool,
    /// Where that file lies. It writes its pictures into no other folder of a
    /// person's than this one.
    place: Option<PathBuf>,
    grpc: Option<u16>,
    /// Never to be said anywhere.
    token: Option<String>,
    keys: Option<PathBuf>,
}

impl Found {
    pub fn id(&self) -> String {
        format!("avd:{}", self.name)
    }

    pub fn serial(&self) -> String {
        format!("emulator-{}", self.console)
    }

    pub fn runs_as(&self, device: &mut Device) {
        device.state = if self.booted { State::On } else { State::Starting };
        device.serial = Some(self.serial());
    }

    fn read(file: PathBuf) -> Option<Self> {
        let pid = file.file_stem()?.to_str()?.strip_prefix("pid_")?.parse::<u32>().ok()?;
        let process = sys::process(pid as sys::Pid)?;
        let told = sdk::read(&file);
        let word = |key: &str| told.get(key).filter(|value| !value.is_empty());
        let folder = word("avd.dir").map(PathBuf::from);
        // It leaves a mark in its folder as its system is up.
        let mark = folder.as_ref().and_then(|folder| std::fs::metadata(folder.join("bootcompleted.ini")).and_then(|file| file.modified()).ok());
        let up = mark.and_then(|at| at.duration_since(UNIX_EPOCH).ok()).is_some_and(|at| at.as_micros() as u64 >= process.started);
        let age = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().saturating_sub(Duration::from_micros(process.started));
        Some(Self {
            name: word("avd.id").or(word("avd.name"))?.clone(),
            pid,
            console: word("port.serial")?.parse().ok()?,
            booted: up || age > UP,
            place: file.parent().map(Path::to_owned),
            grpc: word("grpc.port").and_then(|port| port.parse().ok()),
            token: word("grpc.token").cloned(),
            keys: word("grpc.jwks").map(PathBuf::from),
            folder,
        })
    }
}

impl Found {
    /// One that left no word of itself, by the process that has its folder.
    fn by_itself(pid: u32, folder: &Path) -> Option<Self> {
        let process = sys::process(pid as sys::Pid).filter(|process| process.name.starts_with("qemu-system") || process.name.starts_with("emulator"))?;
        let words = sys::arguments(pid as sys::Pid);
        // Else it took the first that was free.
        let console = after(&words, &["-port", "-ports"]).and_then(|port| port.split(',').next()?.parse().ok()).or_else(|| (5554..5682).step_by(2).find(|&port| sys::port_taken(port) && sys::port_taken(port + 1)))?;
        let up = std::fs::metadata(folder.join("bootcompleted.ini")).and_then(|file| file.modified()).ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).is_some_and(|at| at.as_micros() as u64 >= process.started);
        let age = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().saturating_sub(Duration::from_micros(process.started));
        let name = after(&words, &["-avd"]).or_else(|| words.iter().find_map(|word| word.strip_prefix('@'))).or_else(|| folder.file_stem()?.to_str())?.to_owned();
        let place = folders().into_iter().find(|folder| folder.is_dir());
        Some(Self { name, pid, console, folder: Some(folder.to_owned()), booted: up || age > UP, place, grpc: after(&words, &["-grpc"]).and_then(|port| port.parse().ok()), token: None, keys: None })
    }
}

/// Where each running emulator lays a file about itself.
fn folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mut all = Vec::new();
    if cfg!(target_os = "macos") {
        all.push(home.join("Library/Caches/TemporaryItems/avd/running"));
    } else {
        all.extend(std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join("avd/running")));
        all.push(format!("/run/user/{}/avd/running", sys::uid()).into());
    }
    all.push(home.join(".android/avd/running"));
    all.sort();
    all.dedup();
    all
}

/// All that run: by what they say of themselves, and those of `avds` whose
/// word is gone, as after somebody cleared the caches, by the lock that each
/// has in its own folder.
pub fn running(avds: Option<&Path>) -> Vec<Found> {
    let mut all: Vec<Found> = folders().into_iter().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten().filter_map(|entry| Found::read(entry.path())).collect();
    for entry in avds.and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten() {
        let folder = entry.path();
        if folder.extension().is_some_and(|end| end == "avd")
            && let Some(pid) = sys::small_text(&folder.join("hardware-qemu.ini.lock"), 64).and_then(|told| told.trim_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().ok())
            && !all.iter().any(|one| one.pid == pid)
            && let Some(found) = Found::by_itself(pid, &folder)
        {
            all.push(found);
        }
    }
    all
}

/// The word after one of `names` in what a program was begun with.
fn after<'a>(words: &'a [String], names: &[&str]) -> Option<&'a str> {
    let at = words.iter().position(|word| names.contains(&word.as_str()))?;
    words.get(at + 1).map(String::as_str)
}

/// Where an emulator can write its pictures: beside its word of itself, else
/// in `own`. Those of a Moonship that was ended from without are taken away.
fn place<'a>(beside: Option<&'a Path>, own: &'a Path) -> &'a Path {
    let Some(beside) = beside else { return own };
    for entry in std::fs::read_dir(beside).into_iter().flatten().flatten() {
        let of = entry.file_name().to_str().and_then(|name| name.strip_prefix(PICTURE)?.split('-').next()?.parse::<u32>().ok());
        if of.is_some_and(|pid| pid != std::process::id() && sys::process(pid as sys::Pid).is_none()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    beside
}

/// Whether a graphics card can draw for an emulator that has no window. On
/// Linux that takes a display and a card that draws: a computer in a cloud
/// and one that is only looked at from afar have none.
fn card() -> bool {
    let shown = || ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|name| std::env::var_os(name).is_some());
    let draws = || Path::new("/dev/nvidia0").exists() || std::fs::read_dir("/dev/dri").is_ok_and(|all| all.flatten().any(|one| one.file_name().to_string_lossy().starts_with("renderD")));
    cfg!(target_os = "macos") || shown() && draws()
}

/// Begins one without a window of its own, and with the channel open. What it
/// says goes into `log`. `plain`: it draws all of it itself, also where there
/// is a graphics card.
pub fn start(sdk: &Sdk, name: &str, log: &Path, plain: bool) -> Result<Child, String> {
    if let Some(device) = sdk.devices(&[]).into_iter().find(|one| one.id == format!("avd:{name}"))
        && let Some(why) = device.broken
    {
        return Err(format!("{} cannot be started. {why}", device.name));
    }
    // Two ports beside each other, and a third for the channel.
    let taken: Vec<u16> = running(Some(&sdk.avds)).iter().map(|one| one.console).collect();
    let console = (5554..5682).step_by(2).find(|&port| !taken.contains(&port) && !sys::port_taken(port) && !sys::port_taken(port + 1) && !sys::port_taken(port + 3000)).ok_or("Too many emulators run.")?;
    let mut command = Command::new(sdk.emulator());
    command.args(["-avd", name, "-port", &console.to_string(), "-no-window", "-no-boot-anim", "-no-metrics", "-grpc", &(console + 3000).to_string(), "-grpc-use-token"]);
    // Without a window it would leave the card alone, and of its own two ways
    // to draw it would take the one that needs half as much again.
    if !plain && card() {
        command.args(["-gpu", "host"]);
    } else if cfg!(target_os = "linux") {
        command.args(["-gpu", "swiftshader_indirect"]);
    }
    command.env("ANDROID_HOME", &sdk.root).env("ANDROID_SDK_ROOT", &sdk.root).env("ANDROID_AVD_HOME", &sdk.avds);
    // It is the person's, whoever asked for it.
    for name in ["MOONSHIP_TERMINAL", "MOONSHIP_TOKEN"] {
        command.env_remove(name);
    }
    tool::leave(&mut command, log).map_err(|why| format!("The emulator does not start: {why}"))
}

/// The end of what one has said.
fn said(log: &Path) -> String {
    let said = std::fs::read(log).unwrap_or_default();
    String::from_utf8_lossy(&said[said.len().saturating_sub(1 << 16)..]).into_owned()
}

/// Whether one that was begun has said what it draws with. It is there a
/// moment before that, and ends then where the card is not to its liking.
pub fn draws(log: &Path) -> bool {
    said(log).contains("Graphics Adapter")
}

/// Why one that was begun has ended, from what it said.
pub fn why(log: &Path) -> String {
    let said = said(log);
    let bad = said.lines().rev().find_map(|line| ["FATAL", "PANIC", "ERROR"].iter().find_map(|word| line.trim_start().strip_prefix(word)).map(|rest| rest.trim_start_matches([' ', '|', ':']).trim().to_owned()));
    bad.filter(|line| !line.is_empty()).map_or_else(|| "The emulator ended as it began.".into(), |line| format!("The emulator ended: {line}"))
}

/// Speaks with its console, which every emulator has. `grpc` opens the
/// channel in one that somebody began without.
fn open_channel(found: &Found) -> Result<(), String> {
    let failed = |_: io::Error| "The emulator does not let itself be reached.".to_owned();
    let places: [SocketAddr; 2] = [(Ipv4Addr::LOCALHOST, found.console).into(), (Ipv6Addr::LOCALHOST, found.console).into()];
    let mut socket = places.iter().find_map(|place| TcpStream::connect_timeout(place, Duration::from_secs(2)).ok()).ok_or("The emulator does not let itself be reached.")?;
    socket.reads_within(Some(QUICK)).map_err(failed)?;
    let mut said = BufReader::new(socket.try_clone().map_err(failed)?);
    let mut answered = |what: &str| -> Result<(), String> {
        let mut line = String::new();
        while said.read_line(&mut line).map_err(failed)? > 0 {
            if line.starts_with("OK") {
                return Ok(());
            }
            if line.starts_with("KO") {
                return Err(format!("The emulator refused{what}."));
            }
            line.clear();
        }
        Err("The emulator does not let itself be reached.".into())
    };
    answered("")?;
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let token = sys::small_text(&home.join(".emulator_console_auth_token"), 4096).unwrap_or_default();
    if !token.trim().is_empty() {
        socket.write_all(format!("auth {}\n", token.trim()).as_bytes()).map_err(failed)?;
        answered(" the word for its console")?;
    }
    let port = (found.console + 3000..found.console + 3400).find(|&port| !sys::port_taken(port)).ok_or("No port is free.")?;
    socket.write_all(format!("grpc {port}\n").as_bytes()).map_err(failed)?;
    answered(" to be shown here")?;
    let _ = socket.write_all(b"quit\n");
    Ok(())
}

/// What a finger does: which, whether it is on the glass, and where, from 0
/// to 1 of the picture as it stands upright.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finger {
    pub which: u32,
    pub down: bool,
    pub x: f64,
    pub y: f64,
}

pub enum Order {
    Touch(Vec<Finger>),
    /// By its number in USB HID.
    Key { usage: u32, down: bool },
    Text(String),
    /// By its name in a browser's list of keys.
    Press { key: &'static str, down: bool },
    /// So many quarters clockwise from upright.
    Turn(u32),
    Hinge(f64),
    Location(f64, f64),
    Finger,
}

/// The picture that an emulator has written, and how it is held: so many
/// quarters clockwise from upright.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Shape {
    pub width: u32,
    pub height: u32,
    pub quarter: u32,
}

impl Shape {
    /// From what the emulator tells of its format. It counts the quarters the
    /// other way round.
    fn read(format: &Read) -> Self {
        let turned = format.within(2).int(1).rem_euclid(4) as u32;
        Self { width: format.int(3) as u32, height: format.int(4) as u32, quarter: (4 - turned) % 4 }
    }
}

/// A screen of a device: its width and height, and how round it is at each
/// corner from the top left clockwise.
pub type Round = ((u32, u32), [u32; 4]);

/// Of what Android says of its screens, a line for each.
fn rounds(told: &str) -> Vec<Round> {
    let of = |line: &str| {
        let size = line.split(", ").find_map(|part| part.split_once(" x "))?;
        let size = (size.0.trim().parse().ok()?, size.1.trim().parse().ok()?);
        let corner = |name: &str| {
            let rest = &line[line.find(&format!("RoundedCorner{{position={name},"))?..];
            rest.split("radius=").nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
        };
        Some((size, ["TopLeft", "TopRight", "BottomRight", "BottomLeft"].map(|name| corner(name).unwrap_or(0))))
    };
    told.lines().filter_map(of).collect()
}

pub enum Said {
    /// It has written the next picture. None where its screen is dark.
    Painted(Option<Shape>),
    /// Why, where it has said so.
    Ended(Option<String>),
}

/// Everything that is said to one emulator goes this way, in the order it
/// was said.
pub struct Link {
    pub number: u64,
    pub serial: String,
    /// Where it writes its pictures.
    pub picture: PathBuf,
    channel: Arc<Channel>,
    orders: Sender<Order>,
    /// The call that brings pictures, 0 where nobody looks.
    looks: AtomicU32,
    shape: Arc<Mutex<Shape>>,
    adb: PathBuf,
}

/// Whether the screen is off, which the emulator does not say: it paints a
/// picture of the usual size then, and all of that is black. So is a black
/// page, and Android is asked which of both it is once nothing moves.
#[derive(Clone)]
struct Night {
    adb: PathBuf,
    serial: String,
    /// How many pictures there were, and whether the last one is black.
    painted: Arc<AtomicU64>,
    black: Arc<AtomicBool>,
    asking: Arc<AtomicBool>,
}

impl Night {
    /// A picture was written. `falls` is called where the screen has gone off.
    fn sees(&self, black: bool, falls: impl FnOnce() + Send + 'static) {
        self.black.store(black, Ordering::Relaxed);
        self.painted.fetch_add(1, Ordering::Relaxed);
        if !black || self.asking.swap(true, Ordering::Relaxed) {
            return;
        }
        let night = self.clone();
        let _ = std::thread::Builder::new().name("emulator-night".into()).spawn(move || {
            let painted = || night.painted.load(Ordering::Relaxed);
            let off = loop {
                let before = painted();
                std::thread::sleep(Duration::from_millis(250));
                if painted() != before {
                    continue;
                }
                let off = night.black.load(Ordering::Relaxed) && night.asleep();
                if painted() == before {
                    break off;
                }
            };
            night.asking.store(false, Ordering::Relaxed);
            if off {
                falls();
            }
        });
    }

    fn asleep(&self) -> bool {
        let told = tool::run(Command::new(&self.adb).args(["-s", &self.serial, "shell", "dumpsys power | grep mWakefulness="]), None, QUICK);
        told.is_ok_and(|told| ["Asleep", "Dozing"].iter().any(|word| told.text().contains(word)))
    }
}

/// Whether there is nothing in some of its lines. Of any other picture the
/// first one says that it is not so.
fn is_black(picture: &File, shape: Shape) -> bool {
    let mut line = vec![0; shape.width as usize * 4];
    (0..16).all(|at| {
        let from = u64::from(shape.height) * (2 * at + 1) / 32 * line.len() as u64;
        picture.read_exact_at(&mut line, from).is_ok() && line.as_chunks::<4>().0.iter().all(|dot| dot[..3] == [0; 3])
    })
}

static NEXT: AtomicU64 = AtomicU64::new(1);

impl Drop for Link {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.picture);
    }
}

/// What a call is let in with: the emulator's own word, or one for an hour.
enum Pass {
    Own(String),
    Signed(Signer),
}

impl Link {
    /// Comes to one that runs. It takes a while where it has only begun.
    pub fn new(found: &Found, sdk: &Sdk, folder: &Path, events: &Sender<Event>) -> Result<Arc<Self>, String> {
        let until = Instant::now() + Duration::from_secs(20);
        let again = || running(Some(&sdk.avds)).into_iter().find(|one| one.pid == found.pid).ok_or("The emulator has ended.");
        let mut found = again()?;
        let mut asked = false;
        let (channel, signer) = loop {
            let pass = match (&found.token, &found.keys) {
                (Some(token), _) => Ok(Pass::Own(token.clone())),
                (None, Some(keys)) => Signer::new(keys, folder).map(Pass::Signed),
                (None, None) => Err("The emulator does not let itself be reached.".into()),
            };
            let tried = match (found.grpc, pass) {
                (Some(port), Ok(pass)) => reached(port, pass),
                (None, _) if !asked => {
                    asked = true;
                    open_channel(&found).and(Err("It is not open yet.".into()))
                }
                (None, _) => Err("The emulator does not let itself be reached.".into()),
                (_, Err(why)) => Err(why),
            };
            match tried {
                Ok(both) => break both,
                Err(why) if Instant::now() > until => return Err(why),
                Err(_) => std::thread::sleep(Duration::from_millis(150)),
            }
            found = again()?;
        };
        let channel = Arc::new(channel);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let (orders, taken) = mpsc::channel();
        let shape = Arc::new(Mutex::new(Shape::default()));
        let link = Arc::new(Self {
            number,
            serial: found.serial(),
            picture: place(found.place.as_deref(), folder).join(format!("{PICTURE}{}-{}-{number}.rgba", std::process::id(), found.console)),
            channel: channel.clone(),
            orders,
            looks: AtomicU32::new(0),
            shape: shape.clone(),
            adb: sdk.adb(),
        });
        let keyboard = found.folder.as_ref().is_none_or(|folder| sdk::read(&folder.join("config.ini")).get("hw.keyboard").map(String::as_str) == Some("yes"));
        let hands = Hands { channel: channel.clone(), shape, input: None, keyboard, held: Vec::new(), adb: sdk.adb(), serial: link.serial.clone() };
        let (id, events) = (found.id(), events.clone());
        std::thread::Builder::new()
            .name("emulator-says".into())
            .spawn(move || {
                // An hour's word is renewed before it is over.
                let mut fresh = Instant::now();
                let mut hands = hands;
                loop {
                    match taken.recv_timeout(Duration::from_secs(60)) {
                        Ok(order) => hands.does(order),
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                    if !channel.is_open() {
                        let _ = events.send(Event::Emulator(id, number, Said::Ended(None)));
                        break;
                    }
                    if let Some(signer) = &signer
                        && fresh.elapsed() > Duration::from_secs(45 * 60)
                        && let Ok(word) = signer.word()
                    {
                        channel.renew(word);
                        fresh = Instant::now();
                    }
                }
            })
            .map_err(|why| why.to_string())?;
        Ok(link)
    }

    pub fn does(&self, order: Order) {
        let _ = self.orders.send(order);
    }

    /// Whether the emulator that it was made for still listens.
    pub fn is_open(&self) -> bool {
        self.channel.is_open()
    }

    /// Has it write its pictures from now on, or no more.
    pub fn look(&self, on: bool, id: &str, events: &Sender<Event>) -> Result<(), String> {
        let old = self.looks.swap(0, Ordering::Relaxed);
        if old != 0 {
            self.channel.leave(old);
        }
        if !on {
            let _ = std::fs::remove_file(&self.picture);
            return Ok(());
        }
        let failed = |why: io::Error| format!("The emulator’s picture has no place: {why}");
        let picture = File::options().read(true).write(true).create(true).truncate(true).open(&self.picture).and_then(|file| file.set_len(LARGEST).map(|()| file)).map_err(failed)?;
        let how = Message::new().int(1, 1).text(2, &format!("file://{}", self.picture.display()));
        let night = Night { adb: self.adb.clone(), serial: self.serial.clone(), painted: Arc::default(), black: Arc::default(), asking: Arc::default() };
        let (id, number, events, shape, channel) = (id.to_owned(), self.number, events.clone(), self.shape.clone(), Arc::downgrade(&self.channel));
        let stream = self.channel.follow("streamScreenshot", &Message::new().int(1, 1).within(6, &how), move |said| {
            let said = match said {
                Some(told) => {
                    let now = Shape::read(&Read::new(&told).within(1));
                    let dark = now.width == 0 || now.height == 0;
                    if !dark {
                        *shape.lock().unwrap() = now;
                        let (id, events) = (id.clone(), events.clone());
                        night.sees(is_black(&picture, now), move || drop(events.send(Event::Emulator(id, number, Said::Painted(None)))));
                    }
                    Said::Painted((!dark).then_some(now))
                }
                None => Said::Ended(channel.upgrade().and_then(|channel| channel.refused(None))),
            };
            let _ = events.send(Event::Emulator(id.clone(), number, said));
        });
        self.looks.store(stream.map_err(|_| "The emulator has ended.")?, Ordering::Relaxed);
        Ok(())
    }

    /// It is held another way. Its picture turns with it, whatever is on it;
    /// but where nothing there moves the emulator paints none by itself.
    pub fn turned(&self, to: u32, id: &str, events: &Sender<Event>) {
        if self.looks.load(Ordering::Relaxed) == 0 {
            return;
        }
        let (channel, shape, id, number, events) = (self.channel.clone(), self.shape.clone(), id.to_owned(), self.number, events.clone());
        let how = Message::new().int(1, 1).text(2, &format!("file://{}", self.picture.display()));
        let _ = std::thread::Builder::new().name("emulator-turned".into()).spawn(move || {
            for _ in 0..8 {
                std::thread::sleep(Duration::from_millis(80));
                let Ok(answer) = channel.ask("getScreenshot", &Message::new().int(1, 1).within(6, &how), QUICK) else { return };
                let now = Shape::read(&Read::new(&answer).within(1));
                if now.quarter == to && now.width > 0 && now.height > 0 {
                    *shape.lock().unwrap() = now;
                    let _ = events.send(Event::Emulator(id, number, Said::Painted(Some(now))));
                    return;
                }
            }
        });
    }

    /// One picture as a PNG, without anybody looking.
    pub fn picture(&self, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let answer = self.channel.ask("getScreenshot", &Message::new().int(3, width.into()).int(4, height.into()), QUICK)?;
        let picture = Read::new(&answer).bytes(4).to_vec();
        if picture.is_empty() { Err("Its screen is off.".into()) } else { Ok(picture) }
    }

    /// How its picture stands, asked for where nobody has looked yet.
    pub fn shape(&self) -> Result<Shape, String> {
        let known = *self.shape.lock().unwrap();
        if known.width > 0 && self.looks.load(Ordering::Relaxed) != 0 {
            return Ok(known);
        }
        // Whole, as a smaller one would say its own size: into a file, which
        // is no more than a copy.
        static ONE: AtomicU64 = AtomicU64::new(1);
        let path = self.picture.with_extension(format!("one{}", ONE.fetch_add(1, Ordering::Relaxed)));
        let answer = File::create(&path).and_then(|file| file.set_len(LARGEST)).map_err(|why| format!("The emulator’s picture has no place: {why}")).and_then(|()| {
            let how = Message::new().int(1, 1).text(2, &format!("file://{}", path.display()));
            self.channel.ask("getScreenshot", &Message::new().int(1, 1).within(6, &how), QUICK)
        });
        let _ = std::fs::remove_file(&path);
        let answer = answer?;
        let now = Shape::read(&Read::new(&answer).within(1));
        if now.width == 0 || now.height == 0 {
            return Err("Its screen is off.".into());
        }
        *self.shape.lock().unwrap() = now;
        Ok(now)
    }

    pub fn hinge(&self) -> Option<u32> {
        let answer = self.channel.ask("getPhysicalModel", &Message::new().int(1, 10), QUICK).ok()?;
        Read::new(&answer).within(3).floats(1).first().map(|degrees| degrees.round().clamp(0., 180.) as u32)
    }

    /// How large each of its screens is and how round their corners are, as
    /// it is built.
    pub fn rounds(&self, adb: &Path) -> Vec<Round> {
        let told = tool::run(Command::new(adb).args(["-s", &self.serial, "shell", "dumpsys display | grep DisplayDeviceInfo"]), None, QUICK);
        told.map(|told| rounds(&told.text())).unwrap_or_default()
    }

    pub fn copied(&self) -> Result<String, String> {
        self.channel.ask("getClipboard", &Message::new(), QUICK).map(|answer| Read::new(&answer).text(1))
    }

    pub fn copy(&self, text: &str) -> Result<(), String> {
        self.channel.ask("setClipboard", &Message::new().text(1, text), QUICK).map(drop)
    }

    /// Ends it as its own menu does, with what it keeps of now for next time.
    pub fn shut(&self) -> Result<(), String> {
        self.channel.ask("setVmState", &Message::new().int(1, 5), QUICK).map(drop)
    }
}

fn reached(port: u16, pass: Pass) -> Result<(Channel, Option<Signer>), String> {
    let (word, signer) = match pass {
        Pass::Own(word) => (word, None),
        Pass::Signed(signer) => (signer.word()?, Some(signer)),
    };
    let channel = Channel::connect(port, &word).map_err(|why| format!("The emulator does not let itself be reached: {why}"))?;
    channel.ask("getStatus", &Message::new(), QUICK).map(|_| (channel, signer))
}

/// What does the touching and typing, on a thread of its own.
struct Hands {
    channel: Arc<Channel>,
    shape: Arc<Mutex<Shape>>,
    input: Option<u32>,
    /// Whether it was made with a keyboard: else it hears no key at all, and
    /// from Android 17 on none of its own buttons either.
    keyboard: bool,
    /// What is held of Shift and its like on one without a keyboard, by
    /// Android's numbers.
    held: Vec<u32>,
    adb: PathBuf,
    serial: String,
}

/// Where a place in the picture lies on the panel itself, which does not turn
/// with it.
pub fn on_the_panel(x: f64, y: f64, shape: Shape) -> (i64, i64) {
    let (wide, tall) = if shape.quarter % 2 == 1 { (shape.height, shape.width) } else { (shape.width, shape.height) };
    let (x, y) = raw(x.clamp(0., 1.), y.clamp(0., 1.), shape.quarter);
    let at = |part: f64, size: u32| ((part * f64::from(size)) as i64).min(i64::from(size) - 1).max(0);
    (at(x, wide), at(y, tall))
}

/// Android's number for a key, from its number in USB HID.
fn number_of(usage: u32) -> Option<u32> {
    Some(match usage {
        // A to Z, 1 to 9, 0, and F1 to F12.
        4..=29 => usage + 25,
        30..=38 => usage - 22,
        39 => 7,
        58..=69 => usage + 73,
        // Enter, Escape, Backspace, Tab and the space bar.
        40 => 66,
        41 => 111,
        42 => 67,
        43 => 61,
        44 => 62,
        // - = [ ] \ ; ' ` , . /
        45..=49 => usage + 24,
        51 => 74,
        52 => 75,
        53 => 68,
        54 => 55,
        55 => 56,
        56 => 76,
        57 => 115,
        // Insert, Home, Page Up, Delete, End, Page Down, and the arrows.
        73 => 124,
        74 => 122,
        75 => 92,
        76 => 112,
        77 => 123,
        78 => 93,
        79..=82 => 101 - usage,
        // Control, Shift, Option and Command, left and right.
        224 => 113,
        225 => 59,
        226 => 57,
        227 => 117,
        228 => 114,
        229 => 60,
        230 => 58,
        231 => 118,
        _ => return None,
    })
}

/// The same for one of its own buttons, from its name in a browser's list.
fn number_of_button(key: &str) -> Option<u32> {
    [("GoHome", 3), ("GoBack", 4), ("AudioVolumeUp", 24), ("AudioVolumeDown", 25), ("Power", 26), ("AppSwitch", 187)].into_iter().find(|(name, _)| *name == key).map(|(_, number)| number)
}

/// What has Android itself press the key, together with those that are
/// `held`. It does not wait until an app has dealt with it: that is a fifth of
/// a second for each.
fn pressed(number: u32, held: &[u32]) -> String {
    if held.is_empty() {
        return format!("input keyevent --async {number}");
    }
    let held: String = held.iter().map(|key| format!("{key} ")).collect();
    format!("input keycombination {held}{number}")
}

impl Hands {
    /// A key of one that was made without a keyboard, which the emulator would
    /// drop without a word.
    fn presses(&mut self, usage: u32, down: bool) {
        let Some(number) = number_of(usage) else { return };
        if (224..=231).contains(&usage) {
            self.held.retain(|held| *held != number);
            if down {
                self.held.push(number);
            }
        } else if down {
            self.shell(&pressed(number, &self.held));
        }
    }

    fn says(&mut self, event: &Message) {
        for _ in 0..2 {
            let stream = match self.input {
                Some(stream) => stream,
                None => match self.channel.open("streamInputEvent") {
                    Ok(stream) => *self.input.insert(stream),
                    Err(_) => return,
                },
            };
            if self.channel.say(stream, event).is_ok() {
                return;
            }
            self.input = None;
        }
    }

    fn key(&mut self, event: &Message) {
        self.says(&Message::new().within(1, event));
    }

    fn does(&mut self, order: Order) {
        match order {
            Order::Touch(fingers) => {
                let shape = *self.shape.lock().unwrap();
                if shape.width == 0 {
                    return;
                }
                let mut event = Message::new();
                for one in fingers {
                    let (x, y) = on_the_panel(one.x, one.y, shape);
                    // Without its size it is a finger of nothing to some apps.
                    let touch = Message::new().int(1, x).int(2, y).int(3, one.which.into()).int(4, if one.down { 512 } else { 0 }).int(5, 24).int(6, 24).int(7, 1);
                    event = event.within(1, &touch);
                }
                self.says(&Message::new().within(2, &event));
            }
            Order::Key { usage, down } if self.keyboard => self.key(&Message::new().int(2, i64::from(!down)).int(3, 0x7_0000 | i64::from(usage))),
            Order::Key { usage, down } => self.presses(usage, down),
            Order::Press { key, down } if self.keyboard => self.key(&Message::new().int(2, i64::from(!down)).text(4, key)),
            Order::Press { key, down } => {
                if let Some(number) = number_of_button(key).filter(|_| down) {
                    self.shell(&pressed(number, &[]));
                }
            }
            Order::Text(text) => self.types(&text),
            Order::Turn(quarter) => {
                let degrees = [0., -90., 180., 90.][quarter as usize % 4];
                let value = Message::new().floats(1, &[0., 0., degrees]);
                let _ = self.channel.tell("setPhysicalModel", &Message::new().int(1, 1).within(3, &value));
            }
            Order::Hinge(degrees) => {
                let value = Message::new().floats(1, &[degrees as f32]);
                let _ = self.channel.tell("setPhysicalModel", &Message::new().int(1, 10).within(3, &value));
            }
            Order::Location(north, east) => {
                let _ = self.channel.tell("setGps", &Message::new().double(2, north).double(3, east).double(6, 10.));
            }
            Order::Finger => {
                for touching in [1, 0] {
                    let _ = self.channel.tell("sendFingerprint", &Message::new().int(1, touching).int(2, 1));
                    std::thread::sleep(Duration::from_millis(120));
                }
            }
        }
    }

    /// Any text, whatever keyboard the emulator has: letters of its own as
    /// keys, and the others by its clipboard.
    fn types(&mut self, text: &str) {
        let plain = text.chars().all(|c| matches!(c, ' '..='~' | '\n' | '\t'));
        if plain && self.keyboard && text.len() < 1000 {
            self.key(&Message::new().text(5, text));
            return;
        }
        if plain && !self.keyboard && !text.contains(['\n', '\t']) {
            // In single quotes for its shell, which has each blank as %s.
            let word = text.replace('\'', "'\\''").replace(' ', "%s");
            self.shell(&format!("input text '{word}'"));
            return;
        }
        if self.channel.ask("setClipboard", &Message::new().text(1, text), QUICK).is_ok() {
            // KEYCODE_PASTE, which goes to whatever has the cursor.
            self.shell("input keyevent 279");
        }
    }

    fn shell(&self, line: &str) {
        let _ = tool::run(Command::new(&self.adb).args(["-s", &self.serial, "shell", line]), None, QUICK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_touch_lies_on_the_panel_where_the_picture_has_it_however_it_is_held() {
        let upright = Shape { width: 1080, height: 2400, quarter: 0 };
        assert_eq!(on_the_panel(0.5, 0.25, upright), (540, 600));
        assert_eq!(on_the_panel(1.2, -1., upright), (1079, 0));
        let side = |quarter| Shape { width: 2400, height: 1080, quarter };
        // Its top is to the left, and then to the right.
        assert_eq!(on_the_panel(0., 0., side(3)), (1079, 0));
        assert_eq!(on_the_panel(0., 0., side(1)), (0, 2399));
        assert_eq!(on_the_panel(0.25, 0.5, side(3)), (540, 600));
        assert_eq!(on_the_panel(0., 0., Shape { quarter: 2, ..upright }), (1079, 2399));
    }

    #[test]
    fn how_round_each_screen_is_is_read_of_what_android_says_of_them() {
        let told = r#"  DisplayDeviceInfo{"Built-in Screen": uniqueId="local:46", 1080 x 2424, modeId 1, supportedModes [{id=1, width=1080}], roundedCorners RoundedCorners{[RoundedCorner{position=TopLeft, radius=132, center=Point(132, 132)}, RoundedCorner{position=TopRight, radius=130, center=Point(948, 132)}, RoundedCorner{position=BottomRight, radius=0, center=Point(0, 0)}]}, FLAG_SECURE}
  DisplayDeviceInfo{"Another": uniqueId="local:47", 2076 x 2152, modeId 1}
something else"#;
        assert_eq!(rounds(told), [((1080, 2424), [132, 130, 0, 0]), ((2076, 2152), [0; 4])]);
    }

    #[test]
    fn a_picture_is_black_where_there_is_nothing_in_any_line_of_it() {
        let path = std::env::temp_dir().join(format!("ms-devices-black-{}", std::process::id()));
        let file = File::options().read(true).write(true).create(true).truncate(true).open(&path).unwrap();
        let shape = Shape { width: 40, height: 320, quarter: 0 };
        assert!(!is_black(&file, shape), "there is none yet");
        // How opaque it is says nothing.
        file.write_all_at(&[0, 0, 0, 255].repeat(40 * 320), 0).unwrap();
        assert!(is_black(&file, shape));
        file.write_all_at(&[0, 9, 0, 255], (310 * 40 + 39) * 4).unwrap();
        assert!(!is_black(&file, shape));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn one_without_a_keyboard_has_android_press_its_keys() {
        // A, Z, 1, 0, F1, F12, right, left, down, up, and what has no number.
        let known = [4, 29, 30, 39, 58, 69, 79, 80, 81, 82, 50].map(number_of);
        assert_eq!(known, [Some(29), Some(54), Some(8), Some(7), Some(131), Some(142), Some(22), Some(21), Some(20), Some(19), None]);
        assert_eq!([45, 46, 47, 48, 49].map(number_of), [69, 70, 71, 72, 73].map(Some));
        for button in ["GoHome", "GoBack", "AppSwitch", "Power", "AudioVolumeUp", "AudioVolumeDown"] {
            assert!(number_of_button(button).is_some(), "{button}");
        }
        assert_eq!(pressed(67, &[]), "input keyevent --async 67");
        assert_eq!(pressed(29, &[113]), "input keycombination 113 29");
        assert_eq!(pressed(54, &[113, 59]), "input keycombination 113 59 54");
    }

    #[test]
    fn why_an_emulator_ended_is_what_it_said_last() {
        let log = std::env::temp_dir().join(format!("ms-devices-why-{}", std::process::id()));
        std::fs::write(&log, "INFO    | Storing crashdata\nERROR   | first\nFATAL        | Running multiple emulators with the same AVD is an experimental feature.\nINFO | bye\n").unwrap();
        assert_eq!(why(&log), "The emulator ended: Running multiple emulators with the same AVD is an experimental feature.");
        std::fs::write(&log, "").unwrap();
        assert_eq!(why(&log), "The emulator ended as it began.");
        std::fs::remove_file(&log).unwrap();
    }
}
