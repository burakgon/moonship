//! Profiles of the browser: separate jars of cookies, each with its own
//! storage, history and cache in a folder of Chromium's. Default is the one
//! pages had before profiles came; Private keeps nothing after its pages
//! close; the person adds any others, a name and a colour each. A new page
//! opens in the profile its workspace's project names, else in the one new
//! pages open in. Kept by this App in a file beside its restore file: the
//! browser is this computer's, whichever computer a project is on.
//! The browser of another computer (ADR-0073) has the profiles of that one:
//! what each of them signs in to here is kept in a folder of its own beside
//! this computer's.
//!
//! The file is the one word on the profiles of its computer (ADR-0088): which
//! there are, which agents may use each, and which were brought from a browser
//! of the person's. This App writes it, and so does the Core here for a phone
//! or a window of another computer ([`asked`]), each under a lock.
use crate::chat::js::J;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const DEFAULT: &str = "default";
pub const PRIVATE: &str = "private";
/// As T3 Code allows: a list one can still read through at a glance.
pub const MOST: usize = 24;
pub const LONGEST: usize = 48;

/// The colours a profile's pages are marked with, by their names in menus.
pub const COLOURS: [(&str, [u8; 3]); 8] = [
    ("Blue", [0x4f, 0x7d, 0xff]),
    ("Green", [0x2f, 0xb3, 0x6b]),
    ("Orange", [0xf0, 0x8a, 0x24]),
    ("Purple", [0x9b, 0x5c, 0xf6]),
    ("Pink", [0xe8, 0x4f, 0x9b]),
    ("Teal", [0x1f, 0xa8, 0xb5]),
    ("Yellow", [0xd6, 0xa9, 0x1c]),
    ("Red", [0xe0, 0x44, 0x3e]),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub colour: usize,
    /// Its folder under Chromium's: anew each time its data is cleared.
    pub folder: String,
}

/// What the browser of another computer keeps here, by the name of that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Computer {
    pub name: String,
    /// Its folder under Chromium's: anew each time its sign-ins are cleared.
    pub folder: String,
}

/// What a profile of another computer keeps here: as `Computer` does for its
/// Default. How it is called and marked is as that computer said last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jar {
    pub computer: String,
    pub id: String,
    pub folder: String,
    pub colour: usize,
    pub name: String,
}

/// Which agents may use the pages of a profile, by their accounts as
/// `crate::profiles` names those: `claude`, `claude@work`, `codex`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Agents {
    /// Every one but these, those that come later too.
    But(Vec<String>),
    Only(Vec<String>),
}

impl Default for Agents {
    fn default() -> Agents {
        Agents::But(Vec::new())
    }
}

impl Agents {
    /// Whether the agent of account `key` may: one that nobody knows, `""`,
    /// only where every agent may.
    pub fn have(&self, key: &str) -> bool {
        match self {
            Agents::But(none) => none.is_empty() || !key.is_empty() && !none.iter().any(|of| of == key),
            Agents::Only(some) => !key.is_empty() && some.iter().any(|of| of == key),
        }
    }

    /// The same with `key` let in or kept out.
    pub fn with(&self, key: &str, on: bool) -> Agents {
        let (mut keys, adds) = match self {
            Agents::But(keys) => (keys.clone(), !on),
            Agents::Only(keys) => (keys.clone(), on),
        };
        keys.retain(|of| of != key);
        if adds && plain_key(key) {
            keys.push(key.to_owned());
        }
        if matches!(self, Agents::But(_)) { Agents::But(keys) } else { Agents::Only(keys) }
    }

    /// Whether those that come later may.
    pub fn later(&self) -> bool {
        matches!(self, Agents::But(_))
    }

    /// The same with those that come later let in or kept out: the accounts
    /// `known` now stay as they are.
    pub fn with_later(&self, on: bool, known: &[&str]) -> Agents {
        let kept = |may: bool| known.iter().filter(|key| self.have(key) == may && plain_key(key)).map(|key| (*key).to_owned()).collect();
        if on { Agents::But(kept(false)) } else { Agents::Only(kept(true)) }
    }

    /// The words of the request that has these use profile `id`.
    pub fn request(&self, id: &str) -> Vec<String> {
        let (how, keys) = self.parts();
        ["agents", id, how].into_iter().map(str::to_owned).chain(keys.iter().cloned()).collect()
    }

    /// As the file and a request say it: `but` or `only`, and the accounts.
    fn parts(&self) -> (&'static str, &[String]) {
        match self {
            Agents::But(keys) => ("but", keys),
            Agents::Only(keys) => ("only", keys),
        }
    }

    fn of(how: &str, keys: &[&str]) -> Option<Agents> {
        let keys: Vec<String> = keys.iter().filter(|key| plain_key(key)).take(64).map(|key| (*key).to_owned()).collect();
        match how {
            "but" => Some(Agents::But(keys)),
            "only" => Some(Agents::Only(keys)),
            _ => None,
        }
    }

    pub fn told(&self) -> J {
        let (how, keys) = self.parts();
        J::obj().with("how", how).with("keys", J::Arr(keys.iter().map(|key| J::from(key.as_str())).collect()))
    }

    pub fn read(told: Option<&J>) -> Agents {
        let keys: Vec<&str> = told.map(|told| told.arr("keys").iter().filter_map(J::as_str).collect()).unwrap_or_default();
        told.and_then(|told| Agents::of(told.str("how").unwrap_or_default(), &keys)).unwrap_or_default()
    }
}

/// The profile of the person's own browser that one of these is a copy of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brought {
    /// One here, or one of another computer as a page says that: what a person
    /// has in a browser here is this computer's to know alone.
    pub id: String,
    /// When its sign-ins were brought last, in seconds since 1970: 0 where
    /// what was brought is cleared.
    pub at: u64,
    /// The browser, as `cookies::BROWSERS` names it, and the profile's folder
    /// under that one's.
    pub browser: String,
    pub folder: String,
}

thread_local! {
    /// They as a window kept them last, and how often one did: there is one
    /// list of them, and each window has it.
    static KEPT: RefCell<(usize, Option<Profiles>)> = const { RefCell::new((0, None)) };
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profiles {
    /// The person's own, in the order they were made.
    pub list: Vec<Profile>,
    pub default_folder: String,
    /// Where new pages open that no project's profile takes.
    pub new_pages: String,
    /// A project's profile: by its computer and its root folder.
    pub projects: Vec<(String, String, String)>,
    /// The other computers whose browser was used here.
    pub computers: Vec<Computer>,
    /// The profiles of those that were, beside their Defaults.
    pub jars: Vec<Jar>,
    /// Folders of profiles deleted or cleared, removed when Chromium next
    /// starts.
    pub gone: Vec<String>,
    /// Which agents may use each profile: every one where nothing is said.
    pub agents: Vec<(String, Agents)>,
    /// Where the pages an agent opens open, by its account, whatever the
    /// project says.
    pub opens: Vec<(String, String)>,
    /// Which were brought from a browser of the person's.
    pub from: Vec<Brought>,
    /// What a later version wrote: it stays as it is.
    rest: Vec<String>,
    path: Option<PathBuf>,
    /// The file as it was read or written last, and when that was looked at.
    stamp: Stamp,
    looked: Option<Instant>,
}

/// A file's time and length, by which one that changed is known.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    std::fs::metadata(path).ok().and_then(|file| Some((file.modified().ok()?, file.len())))
}

const HEADER: &str = "moonship browser profiles 1";
/// How long whoever changes the file waits for another who does.
const TURN: Duration = Duration::from_secs(2);

/// Where the profiles of this computer are kept.
fn kept_at() -> Option<PathBuf> {
    crate::restore::path().map(|path| path.with_file_name("browser-profiles"))
}

/// Runs `change` with the file at `path` to itself: another process that
/// changes it waits for its turn.
fn alone<T>(path: &Path, change: impl FnOnce() -> T) -> T {
    let mut lock = path.as_os_str().to_owned();
    lock.push(".lock");
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let lock = std::fs::File::options().create(true).append(true).open(lock);
    if let Ok(lock) = &lock {
        let until = Instant::now() + TURN;
        while matches!(crate::sys::try_lock(lock), Ok(false)) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    change()
}

impl Profiles {
    /// The profiles kept by this App, or only the built-in ones.
    pub fn load() -> Profiles {
        kept_at().map(|path| Profiles::load_at(&path)).unwrap_or_else(|| Profiles::read(""))
    }

    fn load_at(path: &Path) -> Profiles {
        let stamp = stamp(path);
        let text = std::fs::read_to_string(path).unwrap_or_default();
        Profiles { path: Some(path.to_owned()), stamp, ..Profiles::read(&text) }
    }

    /// The file's, where another process changed it since: looked for at
    /// most twice a second.
    pub fn renewed(&mut self) -> Option<Profiles> {
        let path = self.path.as_ref()?;
        if self.looked.is_some_and(|at| at.elapsed() < Duration::from_millis(500)) {
            return None;
        }
        self.looked = Some(Instant::now());
        let now = stamp(path);
        if now.is_none() || now == self.stamp {
            return None;
        }
        let new = Profiles { looked: self.looked, ..Profiles::load_at(path) };
        self.stamp = new.stamp;
        (new.text() != self.text()).then_some(new)
    }

    /// The same at once, before what they say is changed.
    pub fn look_again(&mut self) -> Option<Profiles> {
        self.looked = None;
        self.renewed()
    }

    /// Changes the file of this computer as it is now, and gives what it says
    /// then with what `change` came to.
    pub fn change<T>(change: impl FnOnce(&mut Profiles) -> Result<T, String>) -> Result<(Profiles, T), String> {
        Profiles::change_at(&kept_at().ok_or("There is no home folder to keep the profiles in.")?, change)
    }

    fn change_at<T>(path: &Path, change: impl FnOnce(&mut Profiles) -> Result<T, String>) -> Result<(Profiles, T), String> {
        alone(path, || {
            let mut profiles = Profiles::load_at(path);
            let came = change(&mut profiles)?;
            profiles.write(path)?;
            Ok((profiles, came))
        })
    }

    fn write(&mut self, path: &Path) -> Result<(), String> {
        crate::restore::write(path, self.text().as_bytes()).map_err(|error| format!("The profiles could not be kept: {error}."))?;
        self.stamp = stamp(path);
        Ok(())
    }

    /// What a file says; a line it does not know is left out, as a later
    /// version may add some.
    pub fn read(text: &str) -> Profiles {
        let mut profiles = Profiles { default_folder: "Default".into(), new_pages: DEFAULT.into(), ..Profiles::default() };
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return profiles;
        }
        for line in lines {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields[..] {
                ["default-folder", folder] if plain_folder(folder) => profiles.default_folder = folder.into(),
                ["new-pages", id] => profiles.new_pages = id.into(),
                ["profile", id, colour, folder, name] if plain_id(id) && plain_folder(folder) && profiles.list.len() < MOST => {
                    let name = clean_name(name);
                    if !name.is_empty() && profiles.find(id).is_none() {
                        profiles.list.push(Profile { id: id.into(), name, colour: colour.parse().unwrap_or(0) % COLOURS.len(), folder: folder.into() });
                    }
                }
                ["project", computer, root, id] => profiles.projects.push((computer.into(), root.into(), id.into())),
                ["computer", folder, name] if plain_folder(folder) && !name.is_empty() && profiles.computers.iter().all(|c| c.name != name) => {
                    profiles.computers.push(Computer { name: name.into(), folder: folder.into() });
                }
                ["there", folder, computer, id, colour, name] if plain_folder(folder) && !computer.is_empty() && plain_id(id) && profiles.jar_of(computer, id).is_none() => {
                    let (computer, id, folder) = (computer.into(), id.into(), folder.into());
                    profiles.jars.push(Jar { computer, id, folder, colour: colour.parse().unwrap_or(0) % COLOURS.len(), name: clean_name(name) });
                }
                ["gone", folder] if plain_folder(folder) => profiles.gone.push(folder.into()),
                ["agents", id, how, ref keys @ ..] if let Some(agents) = Agents::of(how, keys) => profiles.agents.push((id.into(), agents)),
                ["opens", key, id] if plain_key(key) => profiles.opens.push((key.into(), id.into())),
                ["from", id, at, browser, folder] => profiles.from.push(Brought { id: id.into(), at: at.parse().unwrap_or(0), browser: browser.into(), folder: folder.into() }),
                ["default-folder" | "new-pages" | "profile" | "project" | "computer" | "there" | "gone" | "agents" | "opens" | "from", ..] | [""] => {}
                _ => profiles.rest.push(line.into()),
            }
        }
        profiles.settle();
        profiles
    }

    /// Nothing is said of a profile that is not there.
    fn settle(&mut self) {
        if !self.known(&self.new_pages) || self.new_pages == PRIVATE {
            self.new_pages = DEFAULT.into();
        }
        let known: Vec<String> = self.ids();
        self.projects.retain(|(_, _, id)| known.contains(id));
        self.agents.retain(|(id, agents)| known.contains(id) && *agents != Agents::default());
        let closed = &self.agents;
        self.opens.retain(|(key, id)| known.contains(id) && closed.iter().find(|(of, _)| of == id).is_none_or(|(_, agents)| agents.have(key)));
        let jars = &self.jars;
        self.from.retain(|from| {
            let (computer, id) = there(&from.id);
            computer.map_or(known.contains(&from.id), |computer| jars.iter().any(|jar| jar.computer == computer && jar.id == id))
        });
    }

    pub fn text(&self) -> String {
        let mut text = format!("{HEADER}\ndefault-folder\t{}\nnew-pages\t{}\n", self.default_folder, self.new_pages);
        for p in &self.list {
            text.push_str(&format!("profile\t{}\t{}\t{}\t{}\n", p.id, p.colour, p.folder, p.name));
        }
        for (computer, root, id) in &self.projects {
            if !computer.contains(['\t', '\n']) && !root.contains(['\t', '\n']) {
                text.push_str(&format!("project\t{computer}\t{root}\t{id}\n"));
            }
        }
        for Computer { name, folder } in &self.computers {
            text.push_str(&format!("computer\t{folder}\t{name}\n"));
        }
        for Jar { computer, id, folder, colour, name } in &self.jars {
            text.push_str(&format!("there\t{folder}\t{computer}\t{id}\t{colour}\t{name}\n"));
        }
        for (id, agents) in &self.agents {
            let (how, keys) = agents.parts();
            text.push_str(&format!("agents\t{id}\t{how}{}\n", keys.iter().map(|key| format!("\t{key}")).collect::<String>()));
        }
        for (key, id) in &self.opens {
            text.push_str(&format!("opens\t{key}\t{id}\n"));
        }
        for Brought { id, at, browser, folder } in &self.from {
            if !folder.contains(['\t', '\n']) {
                text.push_str(&format!("from\t{id}\t{at}\t{browser}\t{folder}\n"));
            }
        }
        for folder in &self.gone {
            text.push_str(&format!("gone\t{folder}\n"));
        }
        for line in &self.rest {
            text.push_str(&format!("{line}\n"));
        }
        text
    }

    /// What a window kept since this was asked last.
    pub fn kept_since(times: &mut usize) -> Option<Profiles> {
        KEPT.with_borrow(|(now, kept)| if std::mem::replace(times, *now) == *now { None } else { kept.clone() })
    }

    /// Keeps them; what could not be written is said where it was asked.
    pub fn save(&mut self) -> Result<(), String> {
        let kept = match self.path.clone() {
            Some(path) => alone(&path, || self.write(&path)),
            None => Ok(()),
        };
        self.share();
        kept
    }

    /// Has the other windows take them up.
    pub fn share(&self) {
        KEPT.with_borrow_mut(|(times, kept)| (*times, *kept) = (*times + 1, Some(self.clone())));
    }

    /// Every profile's id, the built-in ones first.
    pub fn ids(&self) -> Vec<String> {
        [DEFAULT.to_owned(), PRIVATE.to_owned()].into_iter().chain(self.list.iter().map(|p| p.id.clone())).collect()
    }

    pub fn known(&self, id: &str) -> bool {
        id == DEFAULT || id == PRIVATE || self.find(id).is_some()
    }

    pub fn find(&self, id: &str) -> Option<&Profile> {
        self.list.iter().find(|p| p.id == id)
    }

    pub fn name(&self, id: &str) -> String {
        match id {
            DEFAULT => "Default".into(),
            PRIVATE => "Private".into(),
            _ => self.find(id).map(|p| p.name.clone()).or_else(|| self.name_there(id)).unwrap_or_else(|| "Default".into()),
        }
    }

    /// The name of a profile of another computer, by what a page says for it:
    /// that computer's own for its Default.
    fn name_there(&self, id: &str) -> Option<String> {
        let (computer, id) = there(id);
        let computer = computer?;
        Some(match id {
            DEFAULT => computer.to_owned(),
            PRIVATE => "Private".into(),
            id => self.jar_of(computer, id).map(|jar| jar.name.clone()).filter(|name| !name.is_empty()).unwrap_or_else(|| "Another Profile".into()),
        })
    }

    /// The colour of its pages' marks: none for Default, which most pages
    /// are in.
    pub fn colour(&self, id: &str) -> Option<[u8; 3]> {
        let colour = self.find(id).map(|p| p.colour).or_else(|| {
            let (computer, id) = there(id);
            self.jar_of(computer?, id).map(|jar| jar.colour)
        });
        colour.map(|colour| COLOURS[colour % COLOURS.len()].1)
    }

    /// Whether a name may be given to a profile, `except` the one it is.
    pub fn check_name(&self, name: &str, except: Option<&str>) -> Result<String, String> {
        let name = clean_name(name);
        if name.is_empty() {
            return Err("A profile needs a name.".into());
        }
        if name.chars().count() > LONGEST {
            return Err(format!("A profile's name has at most {LONGEST} characters."));
        }
        let taken = ["Default", "Private"].iter().any(|own| own.eq_ignore_ascii_case(&name))
            || self.list.iter().any(|p| Some(p.id.as_str()) != except && p.name.eq_ignore_ascii_case(&name));
        if taken {
            return Err(format!("A profile is called {name} already."));
        }
        Ok(name)
    }

    /// A free name for a new one: "New Profile", "New Profile 2", ...
    pub fn free_name(&self) -> String {
        (1..).map(|n| if n == 1 { "New Profile".to_owned() } else { format!("New Profile {n}") }).find(|name| self.check_name(name, None).is_ok()).unwrap_or_default()
    }

    /// Adds one, its colour the first no other has; its id.
    pub fn add(&mut self, name: &str) -> Result<String, String> {
        if self.list.len() >= MOST {
            return Err(format!("Moonship keeps at most {MOST} profiles: delete one first."));
        }
        let name = self.check_name(name, None)?;
        let id = loop {
            let id = format!("p{}", random_hex());
            if !self.known(&id) {
                break id;
            }
        };
        let colour = (0..COLOURS.len()).find(|c| !self.list.iter().any(|p| p.colour == *c)).unwrap_or(self.list.len() % COLOURS.len());
        self.list.push(Profile { folder: format!("Profile-{id}"), id: id.clone(), name, colour });
        Ok(id)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), String> {
        let name = self.check_name(name, Some(id))?;
        let profile = self.list.iter_mut().find(|p| p.id == id).ok_or(GONE)?;
        profile.name = name;
        Ok(())
    }

    pub fn set_colour(&mut self, id: &str, colour: usize) {
        if let Some(profile) = self.list.iter_mut().find(|p| p.id == id) {
            profile.colour = colour % COLOURS.len();
        }
    }

    /// Its data goes, of one of another computer what that keeps here: a fresh
    /// folder from now on, the old one removed when Chromium next starts.
    pub fn clear(&mut self, id: &str) {
        let kept = match there(id) {
            (Some(name), DEFAULT) => self.computers.iter_mut().find(|computer| computer.name == name).map(|computer| (&mut computer.folder, computer_folder())),
            (Some(name), id) => self.jars.iter_mut().find(|jar| jar.computer == name && jar.id == id).map(|jar| (&mut jar.folder, computer_folder())),
            (None, DEFAULT) => Some((&mut self.default_folder, format!("Default-{}", random_hex()))),
            (None, id) => self.list.iter_mut().find(|profile| profile.id == id).map(|profile| (&mut profile.folder, format!("Profile-{id}-{}", random_hex()))),
        };
        if let Some((folder, fresh)) = kept {
            self.gone.push(std::mem::replace(folder, fresh));
        }
        self.from.iter_mut().filter(|from| from.id == id).for_each(|from| from.at = 0);
    }

    /// It goes with its data; projects that named it take the default.
    pub fn remove(&mut self, id: &str) {
        if let Some(at) = self.list.iter().position(|p| p.id == id) {
            let profile = self.list.remove(at);
            self.gone.push(profile.folder);
        }
        self.settle();
    }

    /// Which agents may use it.
    pub fn agents_of(&self, id: &str) -> Agents {
        self.agents.iter().find(|(of, _)| of == id).map(|(_, agents)| agents.clone()).unwrap_or_default()
    }

    pub fn set_agents(&mut self, id: &str, agents: Agents) {
        self.agents.retain(|(of, _)| of != id);
        self.agents.push((id.to_owned(), agents));
        self.settle();
    }

    /// Whether any profile is closed to any agent.
    pub fn closed_to_some(&self) -> bool {
        !self.agents.is_empty()
    }

    /// Whether the agent of account `key` may use it.
    pub fn allows(&self, id: &str, key: &str) -> bool {
        self.agents.iter().find(|(of, _)| of == id).is_none_or(|(_, agents)| agents.have(key))
    }

    /// Where the pages of the agent of account `key` open, where a person said
    /// so.
    pub fn opens_of(&self, key: &str) -> Option<&str> {
        self.opens.iter().find(|(of, _)| of == key).map(|(_, id)| id.as_str())
    }

    /// Has them open in profile `id`, which that agent may use from then on.
    pub fn set_opens(&mut self, key: &str, id: Option<&str>) {
        self.opens.retain(|(of, _)| of != key);
        if let Some(id) = id.filter(|id| self.known(id) && plain_key(key)) {
            self.opens.push((key.to_owned(), id.to_owned()));
            if !self.allows(id, key) {
                self.set_agents(id, self.agents_of(id).with(key, true));
            }
        }
    }

    /// Where a new page opens for whoever asks in a Terminal of the project at
    /// `root`: the agent of account `key`, or a person. An agent has its own
    /// word first; what it may not use is passed over. None where it may use
    /// no profile at all.
    pub fn opens_in(&self, key: Option<&str>, root: &str) -> Option<String> {
        let may = |id: &&str| key.is_none_or(|key| self.allows(id, key));
        let own = key.and_then(|key| self.opens_of(key)).filter(may);
        let of_project = || self.of_project("local", root).filter(may);
        let new = || Some(self.new_pages.as_str()).filter(may);
        let any = || std::iter::once(DEFAULT).chain(self.list.iter().map(|p| p.id.as_str())).chain([PRIVATE]).find(may);
        own.or_else(of_project).or_else(new).or_else(any).map(str::to_owned)
    }

    /// The copy of a profile of the person's own browser among the profiles of
    /// a computer, `""` for this one, where there is one.
    pub fn copy_of(&self, computer: &str, browser: &str, folder: &str) -> Option<&str> {
        let of = |from: &&Brought| from.browser == browser && from.folder == folder && there(&from.id).0.unwrap_or_default() == computer;
        self.from.iter().find(of).map(|from| from.id.as_str())
    }

    /// Of which profile of the person's own browser `id` is a copy.
    pub fn brought(&self, id: &str) -> Option<&Brought> {
        self.from.iter().find(|from| from.id == id)
    }

    /// A profile for what comes from one of the person's own browser, called
    /// `title`: for the person alone, unless agents may use it too. Its id.
    pub fn bring(&mut self, browser: &str, folder: &str, title: &str, agents: bool) -> Result<String, String> {
        if let Some(id) = self.copy_of("", browser, folder) {
            return Ok(id.to_owned());
        }
        let id = self.add(&self.named_for(title))?;
        self.comes_from(&id, browser, folder);
        if !agents {
            self.set_agents(&id, Agents::Only(Vec::new()));
        }
        Ok(id)
    }

    /// A free name for one that is called `title` where it comes from.
    pub fn named_for(&self, title: &str) -> String {
        let title: String = clean_name(title).chars().take(LONGEST - 4).collect();
        let names = (1..).map(|n| if n == 1 { title.clone() } else { format!("{title} {n}") });
        names.take(MOST + 3).find(|name| self.check_name(name, None).is_ok()).unwrap_or_else(|| self.free_name())
    }

    /// Profile `id`, as a page says it, is a copy of that one.
    pub fn comes_from(&mut self, id: &str, browser: &str, folder: &str) {
        self.from.retain(|from| from.id != id);
        self.from.push(Brought { id: id.into(), at: 0, browser: browser.into(), folder: folder.into() });
    }

    /// Its sign-ins were brought just now.
    pub fn brought_now(&mut self, id: &str) {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        self.from.iter_mut().filter(|from| from.id == id).for_each(|from| from.at = now);
    }

    /// What the browser of this computer keeps here: from its first page on.
    pub fn computer(&mut self, name: &str) -> Computer {
        if let Some(kept) = self.computers.iter().find(|computer| computer.name == name) {
            return kept.clone();
        }
        let new = Computer { name: name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect(), folder: computer_folder() };
        self.computers.push(new.clone());
        new
    }

    /// The computer was removed, and what its browser kept here goes with it.
    pub fn forget_computer(&mut self, name: &str) {
        self.gone.extend(self.computers.extract_if(.., |computer| computer.name == name).map(|computer| computer.folder));
        self.gone.extend(self.jars.extract_if(.., |jar| jar.computer == name).map(|jar| jar.folder));
        self.settle();
    }

    pub fn jar_of(&self, computer: &str, id: &str) -> Option<&Jar> {
        self.jars.iter().find(|jar| jar.computer == computer && jar.id == id)
    }

    /// Has what profile `id` of a computer keeps here, from its first page on,
    /// called and marked as that computer says. Whether that is anything new.
    pub fn jar(&mut self, computer: &str, id: &str, name: &str, colour: usize) -> bool {
        if matches!(id, DEFAULT | PRIVATE) || !plain_id(id) {
            return false;
        }
        let new = Jar { computer: computer.into(), id: id.into(), folder: computer_folder(), colour: colour % COLOURS.len(), name: clean_name(name) };
        match self.jars.iter_mut().find(|jar| jar.computer == computer && jar.id == id) {
            Some(jar) => {
                let new = Jar { folder: jar.folder.clone(), ..new };
                std::mem::replace(jar, new.clone()) != new
            }
            None => {
                self.jars.push(new);
                true
            }
        }
    }

    /// The profiles of a computer are these from now on: what one of them that
    /// is gone there kept here goes. Whether anything did.
    pub fn only_jars(&mut self, computer: &str, ids: &[String]) -> bool {
        let gone: Vec<String> = self.jars.extract_if(.., |jar| jar.computer == computer && !ids.contains(&jar.id)).map(|jar| jar.folder).collect();
        let any = !gone.is_empty();
        self.gone.extend(gone);
        self.settle();
        any
    }

    /// The profile a project names, if any.
    pub fn of_project(&self, computer: &str, root: &str) -> Option<&str> {
        self.projects.iter().find(|(c, r, _)| c == computer && r == root).map(|(_, _, id)| id.as_str())
    }

    /// A project's profile, or none to follow "New pages open in".
    pub fn set_project(&mut self, computer: &str, root: &str, id: Option<&str>) {
        self.projects.retain(|(c, r, _)| !(c == computer && r == root));
        if let Some(id) = id.filter(|id| self.known(id) && *id != PRIVATE) {
            self.projects.push((computer.into(), root.into(), id.into()));
        }
    }

    /// The projects of `computer` that name `id`, by their roots.
    pub fn projects_of(&self, computer: &str, id: &str) -> Vec<&str> {
        self.projects.iter().filter(|(c, _, of)| c == computer && of == id).map(|(_, root, _)| root.as_str()).collect()
    }

    /// They as a window of another computer and a phone are told them: no
    /// folder of Chromium's, and nothing of other computers.
    pub fn told(&self) -> J {
        let row = |id: &str| {
            let mut row = J::obj().with("id", id).with("name", self.name(id)).with("agents", self.agents_of(id).told());
            if let Some(profile) = self.find(id) {
                row.set("colour", profile.colour);
            }
            if let Some(from) = self.brought(id) {
                row.set("from", from.browser.as_str());
            }
            row
        };
        let of_projects = self.projects.iter().filter(|(computer, ..)| computer == "local");
        J::obj()
            .with("profiles", J::Arr(self.ids().iter().map(|id| row(id)).collect()))
            .with("default", self.new_pages.as_str())
            .with("projects", J::Obj(of_projects.map(|(_, root, id)| (root.clone(), J::from(id.as_str()))).collect()))
            .with("opens", J::Obj(self.opens.iter().map(|(key, id)| (key.clone(), J::from(id.as_str()))).collect()))
    }

    /// Those of another computer, as it told them: a name and a mark for each,
    /// and nothing that is this computer's to know. None where it does not
    /// read.
    pub fn read_told(told: &str) -> Option<Profiles> {
        let told = J::parse(told)?;
        let mut profiles = Profiles::read("");
        for row in told.arr("profiles") {
            let id = row.str("id").unwrap_or_default();
            if plain_id(id) && profiles.find(id).is_none() && profiles.list.len() < MOST {
                let colour = row.num("colour").unwrap_or_default() as usize % COLOURS.len();
                profiles.list.push(Profile { id: id.into(), name: clean_name(row.str("name").unwrap_or_default()), colour, folder: String::new() });
                if let Some(browser) = row.str("from") {
                    profiles.from.push(Brought { id: id.into(), at: 1, browser: browser.into(), folder: String::new() });
                }
            }
            profiles.agents.push((id.into(), Agents::read(row.get("agents"))));
        }
        profiles.new_pages = told.str("default").unwrap_or(DEFAULT).into();
        let pairs = |key: &str| -> Vec<(String, String)> {
            let members = told.get(key).map(J::members).unwrap_or_default();
            members.iter().filter_map(|(name, id)| Some((name.clone(), id.as_str()?.to_owned()))).collect()
        };
        profiles.projects = pairs("projects").into_iter().map(|(root, id)| ("local".into(), root, id)).collect();
        profiles.opens = pairs("opens");
        profiles.settle();
        Some(profiles)
    }

    /// Does what a request for this computer's profiles says, `words` after
    /// `browser`; the id of a profile it made. A window here changes its own
    /// by the same words.
    pub fn does(&mut self, words: &[&str]) -> Result<Option<String>, String> {
        let gone = || GONE.to_owned();
        let is = |id: &str| if self.known(id) { Ok(()) } else { Err(gone()) };
        match *words {
            ["add", name, ref whose @ ..] if whose.len() < 2 => {
                let id = self.add(name)?;
                // For the person alone, as one with sign-ins of their browser.
                if whose == ["alone"] {
                    self.set_agents(&id, Agents::Only(Vec::new()));
                }
                return Ok(Some(id));
            }
            ["rename", id, name] => self.rename(id, name)?,
            ["colour", id, colour] => {
                self.find(id).ok_or_else(gone)?;
                self.set_colour(id, colour.parse().map_err(|_| UNKNOWN)?);
            }
            ["remove", id] => {
                self.find(id).ok_or_else(gone)?;
                self.remove(id);
            }
            ["agents", id, how, ref keys @ ..] => {
                is(id)?;
                self.set_agents(id, Agents::of(how, keys).ok_or(UNKNOWN)?);
            }
            ["opens", key, ""] => self.set_opens(key, None),
            ["opens", key, id] => {
                is(id)?;
                self.set_opens(key, Some(id));
            }
            ["project", root, ""] => self.set_project("local", root, None),
            ["project", root, id] => {
                is(id)?;
                self.set_project("local", root, Some(id));
            }
            ["new-pages", id] if id != PRIVATE => {
                is(id)?;
                self.new_pages = id.into();
            }
            _ => return Err(UNKNOWN.into()),
        }
        Ok(None)
    }

    /// What the browser is told: the profiles, where new pages open, each
    /// Terminal's project's profile and what to remove.
    pub fn words(&self, terminals: &[(u32, String)]) -> String {
        use crate::json::quoted;
        let mut rows = vec![format!("{{\"id\":\"default\",\"name\":\"Default\",\"folder\":{}}}", quoted(&self.default_folder))];
        rows.extend(self.list.iter().map(|p| format!("{{\"id\":{},\"name\":{},\"folder\":{}}}", quoted(&p.id), quoted(&p.name), quoted(&p.folder))));
        let terminals: Vec<String> = terminals.iter().map(|(id, profile)| format!("\"{id}\":{}", quoted(profile))).collect();
        let gone: Vec<String> = self.gone.iter().map(|folder| quoted(folder)).collect();
        format!("{{\"profiles\":[{}],\"default\":{},\"terminals\":{{{}}},\"gone\":[{}]}}", rows.join(","), quoted(&self.new_pages), terminals.join(","), gone.join(","))
    }
}

/// What the browser is told to import: the profile, the sites ticked,
/// the hosts whose cookies it has that go first, and each cookie as
/// Chromium sets one. A cookie of a host alone has no domain; one of a
/// domain keeps its dot.
///
/// The hosts are those of the cookies brought, which the reader took by
/// `cookies::site`: a cookie the profile has goes only where one of the
/// same host comes in its place, never one of a site that was not ticked,
/// as `app.localhost` is not `localhost`'s.
pub fn import_words(profile: &str, sites: &[String], cookies: &[crate::cookies::Cookie]) -> String {
    use crate::json::quoted;
    let sites: Vec<String> = sites.iter().map(|site| quoted(site)).collect();
    let mut hosts: Vec<String> = cookies.iter().map(|c| c.host.trim_start_matches('.').to_ascii_lowercase()).filter(|host| !host.is_empty()).collect();
    hosts.sort();
    hosts.dedup();
    let hosts: Vec<String> = hosts.iter().map(|host| quoted(host)).collect();
    let rows: Vec<String> = cookies
        .iter()
        .map(|c| {
            let domain = if c.host.starts_with('.') { quoted(&c.host) } else { "\"\"".into() };
            format!(
                "{{\"url\":{},\"name\":{},\"value\":{},\"domain\":{domain},\"path\":{},\"secure\":{},\"httponly\":{},\"expires\":{},\"samesite\":{}}}",
                quoted(&c.url()),
                quoted(&c.name),
                quoted(&c.value),
                quoted(if c.path.is_empty() { "/" } else { &c.path }),
                c.secure,
                c.http_only,
                c.expires.unwrap_or(0).max(0),
                c.same_site.cef(),
            )
        })
        .collect();
    format!("{{\"profile\":{},\"sites\":[{}],\"replace\":[{}],\"cookies\":[{}]}}", quoted(profile), sites.join(","), hosts.join(","), rows.join(","))
}

/// What is said to one that names a profile there is no longer.
const GONE: &str = "That browser profile is gone.";
/// What is said to a request that is none of these.
pub const UNKNOWN: &str = "This Moonship does not know that of the browser's profiles.";
/// What a program is refused, as `who` says it.
pub const CANNOT: &str = "change the browser's profiles";

/// Whether the words of a request, `browser` and those after it, are a
/// person's alone: all but the list, which tells names and no sign-in.
pub fn needs_person(words: &[&str]) -> bool {
    !matches!(words, ["browser", "list"])
}

/// Answers a window or a phone that asks for this computer's profiles, by the
/// words after `browser`: with all of them as they are then, and with the id
/// of one it made as `made`.
pub fn asked(words: &[&str]) -> Result<String, String> {
    let (profiles, made) = match words {
        ["list"] => (Profiles::load(), None),
        words => Profiles::change(|profiles| profiles.does(words))?,
    };
    let told = profiles.told();
    Ok(match made {
        Some(id) => told.with("made", id),
        None => told,
    }
    .text())
}

/// The other computer whose browser a page is in, by what the page says for
/// its profile: “@”, that one's name and, but for its Default, “/” and the
/// profile's id there.
pub fn computer_of(id: &str) -> Option<&str> {
    there(id).0
}

/// The same with the profile's id on its own computer.
pub fn there(id: &str) -> (Option<&str>, &str) {
    match id.strip_prefix('@') {
        Some(rest) => rest.split_once('/').map_or((Some(rest), DEFAULT), |(computer, id)| (Some(computer), id)),
        None => (None, id),
    }
}

/// What a page says for profile `id` of `computer`, which is `""` for this
/// one.
pub fn said(computer: &str, id: &str) -> String {
    match (computer, id) {
        ("", id) => id.to_owned(),
        (computer, DEFAULT) => format!("@{computer}"),
        (computer, id) => format!("@{computer}/{id}"),
    }
}

/// A name as it is kept: on one line, without space around it.
fn clean_name(name: &str) -> String {
    name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_owned()
}

/// An agent's account, as `crate::profiles` writes one: `claude@work`.
fn plain_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 80 && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '-' | '_' | '.'))
}

fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric()) && id != DEFAULT && id != PRIVATE
}

/// A folder of Chromium's that Moonship named: one level, as the browser
/// checks it too.
fn plain_folder(folder: &str) -> bool {
    !folder.is_empty() && folder.len() <= 64 && folder != "Global" && folder.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// A folder for the browser of a computer: none says whose it is, for a name
/// may have any letters.
fn computer_folder() -> String {
    format!("Computer-{}", random_hex())
}

fn random_hex() -> String {
    let mut bytes = [0u8; 4];
    if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
        let _ = std::io::Read::read_exact(&mut file, &mut bytes);
    }
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    format!("{:08x}", u32::from_le_bytes(bytes) ^ nanos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_are_kept_and_read_back_and_a_bent_file_reads_as_far_as_it_is_whole() {
        let mut profiles = Profiles::read("");
        let work = profiles.add("Work").unwrap();
        assert_eq!(profiles.add(" work ").unwrap_err(), "A profile is called work already.");
        assert!(profiles.add("Private").is_err());
        profiles.set_project("local", "/Users/ada/site", Some(&work));
        profiles.new_pages = work.clone();
        profiles.clear(DEFAULT);
        let text = profiles.text();
        let back = Profiles::read(&text);
        assert_eq!(back.list, profiles.list);
        assert_eq!((back.new_pages.as_str(), back.of_project("local", "/Users/ada/site")), (work.as_str(), Some(work.as_str())));
        assert_eq!(back.gone, ["Default"]);
        assert!(back.default_folder.starts_with("Default-"));
        // A later version's lines are passed over; a folder that leads out
        // is never taken.
        let bent = format!("{text}future\tline\nprofile\tpx\t0\t../x\tEvil\ngone\t../..\n");
        let read = Profiles::read(&bent);
        assert_eq!((read.list.len(), read.gone.len()), (1, 1));
        assert!(read.text().ends_with("future\tline\n"));
        profiles.remove(&work);
        assert_eq!((profiles.new_pages.as_str(), profiles.projects.len()), (DEFAULT, 0));
        assert!(profiles.words(&[(7, DEFAULT.into())]).contains("\"7\":\"default\""));
    }

    #[test]
    fn the_browser_of_a_computer_keeps_its_folder_until_it_is_signed_out_or_removed() {
        let mut profiles = Profiles::read("");
        let studio = profiles.computer("studio");
        assert_eq!(profiles.computer("studio"), studio);
        let attic = profiles.computer("Büro PC");
        assert!(plain_folder(&studio.folder) && plain_folder(&attic.folder) && studio.folder != attic.folder);
        // It is no profile, and none that a page here could open in.
        assert!(!profiles.known("studio") && profiles.ids() == [DEFAULT, PRIVATE]);
        assert_eq!(Profiles::read(&profiles.text()).computers, [studio.clone(), attic.clone()]);
        profiles.clear("@studio");
        let anew = profiles.computer("studio");
        assert_ne!(anew.folder, studio.folder);
        profiles.forget_computer("Büro PC");
        profiles.forget_computer("nobody");
        let back = Profiles::read(&profiles.text());
        assert_eq!((back.computers, back.gone), (vec![anew], vec![studio.folder, attic.folder]));
    }

    /// What the person said of agents, and what came from a browser of theirs,
    /// is kept with the profile and goes with it. What a later version wrote
    /// stays.
    #[test]
    fn who_may_use_a_profile_and_where_it_came_from_are_kept_with_it() {
        let mut profiles = Profiles::read("");
        let chrome = profiles.bring("Chrome", "Profile 1", "Chrome · Work", false).unwrap();
        assert_eq!(profiles.bring("Chrome", "Profile 1", "Chrome · Home", true).unwrap(), chrome);
        assert_eq!((profiles.copy_of("", "Chrome", "Profile 1"), profiles.copy_of("studio", "Chrome", "Profile 1"), profiles.name(&chrome).as_str()), (Some(chrome.as_str()), None, "Chrome · Work"));
        assert!(!profiles.allows(&chrome, "claude") && !profiles.allows(&chrome, "") && profiles.allows(DEFAULT, "") && profiles.allows(DEFAULT, "claude"));
        profiles.set_agents(&chrome, profiles.agents_of(&chrome).with("claude@work", true));
        profiles.set_agents(DEFAULT, profiles.agents_of(DEFAULT).with("codex", false));
        assert!(profiles.allows(&chrome, "claude@work") && !profiles.allows(&chrome, "claude") && !profiles.allows(DEFAULT, "codex") && !profiles.allows(DEFAULT, "") && profiles.allows(DEFAULT, "pi"));
        // Where its pages open it may work, and where it may not they do not
        // open.
        profiles.set_opens("codex", Some(&chrome));
        assert!(profiles.allows(&chrome, "codex") && profiles.opens_of("codex") == Some(chrome.as_str()));
        profiles.set_agents(&chrome, profiles.agents_of(&chrome).with("codex", false));
        assert_eq!(profiles.opens_of("codex"), None);
        profiles.set_opens("claude@work", Some(&chrome));
        profiles.brought_now(&chrome);
        assert!(profiles.brought(&chrome).unwrap().at > 1_700_000_000);
        // A second one of that name is told apart.
        let other = profiles.bring("Arc", "Default", "Chrome · Work", true).unwrap();
        assert_eq!((profiles.name(&other).as_str(), profiles.allows(&other, "")), ("Chrome · Work 2", true));

        let later = format!("{}shade\t{chrome}\tdark\nagents\tp0\tonly\tcodex\nagents\t{other}\tsome\tcodex\n", profiles.text());
        let back = Profiles::read(&later);
        assert_eq!((&back.agents, &back.opens, &back.from), (&profiles.agents, &profiles.opens, &profiles.from));
        assert!(back.text().ends_with(&format!("shade\t{chrome}\tdark\n")) && !back.text().contains("\tp0\t"), "{}", back.text());
        // Cleared, it has nothing of the browser's any more; gone, nobody
        // speaks of it.
        profiles.clear(&chrome);
        assert_eq!(profiles.brought(&chrome).unwrap().at, 0);
        profiles.remove(&chrome);
        assert!(profiles.opens.is_empty() && profiles.agents.len() == 1 && profiles.from.len() == 1);
    }

    #[test]
    fn a_page_opens_where_its_agent_its_project_or_the_person_said_and_that_one_may() {
        let mut profiles = Profiles::read("");
        let (work, shop) = (profiles.add("Work").unwrap(), profiles.add("Shop").unwrap());
        let opens = |profiles: &Profiles, key| profiles.opens_in(key, "/site").unwrap_or_default();
        assert_eq!([opens(&profiles, None), opens(&profiles, Some("codex"))], [DEFAULT, DEFAULT]);
        profiles.new_pages.clone_from(&shop);
        assert_eq!(opens(&profiles, Some("codex")), shop);
        profiles.set_project("local", "/site", Some(&work));
        assert_eq!([opens(&profiles, None), opens(&profiles, Some("codex"))], [work.as_str(), work.as_str()]);
        profiles.set_opens("codex", Some(DEFAULT));
        assert_eq!([opens(&profiles, None), opens(&profiles, Some("codex"))], [work.as_str(), DEFAULT]);
        // What it may not use is passed over, down to nothing.
        for (closed, next) in [(DEFAULT, work.as_str()), (&work, &shop), (&shop, PRIVATE), (PRIVATE, "")] {
            profiles.set_agents(closed, Agents::But(vec!["codex".into()]));
            assert_eq!(opens(&profiles, Some("codex")), next);
        }
        assert_eq!(opens(&profiles, None), work);
    }

    /// The profiles of another computer: what each keeps here, by the name and
    /// the mark it has there.
    #[test]
    fn each_profile_of_another_computer_keeps_a_folder_of_its_own() {
        let mut theirs = Profiles::read("");
        let work = theirs.add("Work").unwrap();
        theirs.set_colour(&work, 4);
        theirs.set_agents(&work, Agents::Only(vec!["codex".into()]));
        theirs.set_project("local", "/srv/site", Some(&work));
        theirs.set_project("studio", "/elsewhere", Some(&work));
        theirs.bring("Chrome", "Default", "Chrome", true).unwrap();
        let told = Profiles::read_told(&theirs.told().text()).unwrap();
        assert!(!theirs.told().text().contains("Profile-"), "{}", theirs.told().text());
        assert_eq!((told.name(&work).as_str(), told.agents_of(&work), told.of_project("local", "/srv/site")), ("Work", Agents::Only(vec!["codex".into()]), Some(work.as_str())));
        assert_eq!((told.projects.len(), told.from[0].browser.as_str()), (1, "Chrome"));
        assert!(Profiles::read_told("no").is_none() && Profiles::read_told("{}").is_some_and(|empty| empty.ids() == [DEFAULT, PRIVATE]));

        let mut mine = Profiles::read("");
        let default = mine.computer("studio").folder;
        let id = said("studio", &work);
        assert_eq!((id.as_str(), there(&id), computer_of(&id)), (format!("@studio/{work}").as_str(), (Some("studio"), work.as_str()), Some("studio")));
        assert_eq!((said("studio", DEFAULT).as_str(), there("@studio"), there(&work), said("", &work)), ("@studio", (Some("studio"), DEFAULT), (None, work.as_str()), work.clone()));
        assert!(mine.jar("studio", &work, "Work", 4) && !mine.jar("studio", &work, "Work", 4) && mine.jar("studio", &work, "Office", 4));
        assert!(!mine.jar("studio", DEFAULT, "Default", 0) && !mine.jar("studio", "../x", "x", 0));
        assert_eq!((mine.name(&id).as_str(), mine.colour(&id), mine.name("@studio").as_str(), mine.known(&id)), ("Office", Some(COLOURS[4].1), "studio", false));
        let folder = mine.jar_of("studio", &work).unwrap().folder.clone();
        // What came from a browser here is this computer's to know.
        mine.comes_from(&id, "Chrome", "Default");
        mine.brought_now(&id);
        assert_eq!((mine.copy_of("studio", "Chrome", "Default"), mine.copy_of("", "Chrome", "Default")), (Some(id.as_str()), None));
        let kept = Profiles::read(&mine.text());
        assert_eq!((&kept.jars, &kept.from), (&mine.jars, &mine.from));
        // Each is cleared alone.
        mine.clear(&id);
        assert!(mine.jar_of("studio", &work).unwrap().folder != folder && mine.gone == [folder.clone()] && mine.brought(&id).unwrap().at == 0);
        assert_eq!(mine.computer("studio").folder, default);
        mine.clear("@studio");
        assert!(mine.computer("studio").folder != default && mine.gone == [folder.clone(), default.clone()]);
        assert!(!mine.only_jars("studio", std::slice::from_ref(&work)) && mine.only_jars("studio", &[]) && mine.jars.is_empty() && mine.from.is_empty());
        mine.jar("studio", &work, "Work", 4);
        mine.forget_computer("studio");
        assert!(mine.jars.is_empty() && mine.computers.is_empty() && mine.gone.len() == 5);
    }

    /// A phone and a window of another computer change them beside this App,
    /// which takes up what they left.
    #[test]
    fn what_is_asked_from_elsewhere_changes_the_file_and_the_app_takes_it_up() {
        let folder = std::env::temp_dir().join(format!("ms-browser-profiles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join("browser-profiles");
        let asks = |words: &[&str]| Profiles::change_at(&path, |profiles| profiles.does(words));
        let work = asks(&["add", "Work"]).unwrap().1.unwrap();
        let mut app = Profiles::load_at(&path);
        assert_eq!((app.name(&work).as_str(), app.renewed()), ("Work", None));
        for words in [&["rename", &work, "Office"][..], &["colour", &work, "3"], &["agents", &work, "only", "codex", "claude@work"], &["opens", "codex", &work], &["project", "/site", &work], &["new-pages", &work]] {
            asks(words).unwrap();
        }
        assert_eq!(app.renewed(), None, "it was looked at a moment ago");
        app.looked = None;
        let new = app.renewed().unwrap();
        assert_eq!((new.name(&work).as_str(), new.colour(&work), new.opens_of("codex"), new.new_pages.as_str()), ("Office", Some(COLOURS[3].1), Some(work.as_str()), work.as_str()));
        assert_eq!((new.agents_of(&work), new.of_project("local", "/site")), (Agents::Only(vec!["codex".into(), "claude@work".into()]), Some(work.as_str())));
        assert!(app.renewed().is_none());
        for (words, why) in [
            (&["agents", "p0", "only"][..], "That browser profile is gone."),
            (&["rename", &work, "Private"], "A profile is called Private already."),
            (&["agents", &work, "some"], UNKNOWN),
            (&["add", "One", "alone", "two"], UNKNOWN),
            (&["new-pages", PRIVATE], UNKNOWN),
            (&["shade", &work], UNKNOWN),
        ] {
            assert_eq!(asks(words).unwrap_err(), why, "{words:?}");
        }
        let (now, mine) = asks(&["add", "Mine", "alone"]).unwrap();
        assert!(mine.is_some_and(|id| !now.allows(&id, "codex")));
        asks(&["project", "/site", ""]).unwrap();
        asks(&["opens", "codex", ""]).unwrap();
        let left = asks(&["remove", &work]).unwrap().0;
        assert_eq!((left.ids().len(), left.gone.len(), left.agents.len(), left.new_pages.as_str()), (3, 1, 1, DEFAULT));
        assert!(needs_person(&["browser", "add", "x"]) && needs_person(&["browser"]) && needs_person(&["browser", "list", "x"]) && !needs_person(&["browser", "list"]));
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Each window has the profiles as another left them last, and takes
    /// them up once.
    #[test]
    fn what_one_window_keeps_of_the_profiles_the_others_have() {
        let (mut one, mut two) = (0, 0);
        assert!(Profiles::kept_since(&mut one).is_none());
        let mut profiles = Profiles::read("");
        let work = profiles.add("Work").unwrap();
        profiles.save().unwrap();
        for times in [&mut one, &mut two] {
            assert!(Profiles::kept_since(times).is_some_and(|kept| kept.known(&work)));
            assert!(Profiles::kept_since(times).is_none());
        }
    }

    #[test]
    fn an_import_replaces_the_cookies_of_no_host_it_does_not_bring() {
        use crate::cookies::{Cookie, SameSite, site};
        let cookie = |host: &str| Cookie { host: host.into(), name: "sid".into(), value: "1".into(), path: "/".into(), expires: None, secure: false, http_only: false, same_site: SameSite::Lax };
        // What the browser deletes in the profile before it writes: the
        // hosts the request names, each as it is, a leading dot or not.
        let replaced = |words: &str, host: &str| {
            let value = crate::json::parse(words).expect("JSON");
            let hosts: Vec<String> = match value.get("replace").map(|v| &v.kind) {
                Some(crate::json::Kind::Array(items)) => items.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect(),
                _ => Vec::new(),
            };
            hosts.contains(&host.trim_start_matches('.').to_ascii_lowercase())
        };
        // A site of one label: what is under it is a site of its own.
        let sites = ["localhost".to_owned()];
        let brought: Vec<Cookie> = ["localhost", ".localhost"].iter().map(|h| cookie(h)).filter(|c| sites.contains(&site(&c.host))).collect();
        let words = import_words("p1", &sites, &brought);
        assert!(replaced(&words, "localhost") && replaced(&words, ".localhost"), "{words}");
        assert_eq!(site("app.localhost"), "app.localhost");
        assert!(!replaced(&words, "app.localhost") && !replaced(&words, ".app.localhost"), "{words}");
        // A listed suffix is a site of its own, and each name under it too.
        let sites = ["github.io".to_owned()];
        let brought: Vec<Cookie> = [".github.io", "ada.github.io"].iter().map(|h| cookie(h)).filter(|c| sites.contains(&site(&c.host))).collect();
        let words = import_words("p1", &sites, &brought);
        assert!(replaced(&words, "github.io"), "{words}");
        assert!(!replaced(&words, "ada.github.io") && !replaced(&words, "blog.github.io"), "{words}");
    }

    #[test]
    fn the_browser_is_told_each_cookie_as_chromium_sets_one() {
        use crate::cookies::{Cookie, SameSite};
        let cookie = |host: &str, secure, expires| Cookie { host: host.into(), name: "id\"x".into(), value: "a\\b".into(), path: "/app".into(), expires, secure, http_only: true, same_site: SameSite::Lax };
        let words = import_words("p1", &["github.com".into()], &[cookie(".github.com", true, Some(1_900_000_000)), cookie("gist.github.com", false, None)]);
        let value = crate::json::parse(&words).expect("JSON");
        assert_eq!(value.get("profile").and_then(crate::json::Value::as_str), Some("p1"));
        assert!(words.contains("{\"url\":\"https://github.com/app\",\"name\":\"id\\\"x\",\"value\":\"a\\\\b\",\"domain\":\".github.com\",\"path\":\"/app\",\"secure\":true,\"httponly\":true,\"expires\":1900000000,\"samesite\":2}"), "{words}");
        assert!(words.contains("\"url\":\"http://gist.github.com/app\",") && words.contains("\"domain\":\"\",") && words.contains("\"expires\":0,"), "{words}");
    }
}
