//! Profiles of the browser: separate jars of cookies, each with its own
//! storage, history and cache in a folder of Chromium's. Default is the one
//! pages had before profiles came; Private keeps nothing after its pages
//! close; the person adds any others, a name and a colour each. A new page
//! opens in the profile its workspace's project names, else in the one new
//! pages open in. Kept by this App in a file beside its restore file: the
//! browser is this computer's, whichever computer a project is on.
//! The browser of another computer (ADR-0073) keeps its sign-ins in a folder
//! of its own beside them. It is no profile one can choose.
use std::cell::RefCell;
use std::path::PathBuf;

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
    /// Folders of profiles deleted or cleared, removed when Chromium next
    /// starts.
    pub gone: Vec<String>,
    path: Option<PathBuf>,
}

const HEADER: &str = "moonship browser profiles 1";

impl Profiles {
    /// The profiles kept by this App, or only the built-in ones.
    pub fn load() -> Profiles {
        let path = crate::restore::path().map(|path| path.with_file_name("browser-profiles"));
        let text = path.as_ref().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
        let mut profiles = Profiles::read(&text);
        profiles.path = path;
        profiles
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
                ["gone", folder] if plain_folder(folder) => profiles.gone.push(folder.into()),
                _ => {}
            }
        }
        if !profiles.known(&profiles.new_pages) || profiles.new_pages == PRIVATE {
            profiles.new_pages = DEFAULT.into();
        }
        let known: Vec<String> = profiles.ids();
        profiles.projects.retain(|(_, _, id)| known.contains(id));
        profiles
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
        for folder in &self.gone {
            text.push_str(&format!("gone\t{folder}\n"));
        }
        text
    }

    /// What a window kept since this was asked last.
    pub fn kept_since(times: &mut usize) -> Option<Profiles> {
        KEPT.with_borrow(|(now, kept)| if std::mem::replace(times, *now) == *now { None } else { kept.clone() })
    }

    /// Keeps them; what could not be written is said where it was asked.
    pub fn save(&self) -> Result<(), String> {
        KEPT.with_borrow_mut(|(times, kept)| (*times, *kept) = (*times + 1, Some(self.clone())));
        let Some(path) = &self.path else { return Ok(()) };
        crate::restore::write(path, self.text().as_bytes()).map_err(|error| format!("The profiles could not be kept: {error}."))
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
            _ => self.find(id).map(|p| p.name.clone()).or_else(|| computer_of(id).map(str::to_owned)).unwrap_or_else(|| "Default".into()),
        }
    }

    /// The colour of its pages' marks: none for Default, which most pages
    /// are in.
    pub fn colour(&self, id: &str) -> Option<[u8; 3]> {
        self.find(id).map(|p| COLOURS[p.colour % COLOURS.len()].1)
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
        let profile = self.list.iter_mut().find(|p| p.id == id).ok_or("The profile is gone.")?;
        profile.name = name;
        Ok(())
    }

    pub fn set_colour(&mut self, id: &str, colour: usize) {
        if let Some(profile) = self.list.iter_mut().find(|p| p.id == id) {
            profile.colour = colour % COLOURS.len();
        }
    }

    /// Its data goes: a fresh folder from now on, the old one removed when
    /// Chromium next starts.
    pub fn clear(&mut self, id: &str) {
        if id == DEFAULT {
            let fresh = format!("Default-{}", random_hex());
            self.gone.push(std::mem::replace(&mut self.default_folder, fresh));
        } else if let Some(profile) = self.list.iter_mut().find(|p| p.id == id) {
            let fresh = format!("Profile-{}-{}", profile.id, random_hex());
            self.gone.push(std::mem::replace(&mut profile.folder, fresh));
        }
    }

    /// It goes with its data; projects that named it take the default.
    pub fn remove(&mut self, id: &str) {
        if let Some(at) = self.list.iter().position(|p| p.id == id) {
            let profile = self.list.remove(at);
            self.gone.push(profile.folder);
        }
        self.projects.retain(|(_, _, of)| of != id);
        if self.new_pages == id {
            self.new_pages = DEFAULT.into();
        }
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

    /// The sign-ins in the browser of a computer go: a fresh folder from now
    /// on, the old one removed when Chromium next starts.
    pub fn sign_out(&mut self, name: &str) {
        if let Some(computer) = self.computers.iter_mut().find(|computer| computer.name == name) {
            self.gone.push(std::mem::replace(&mut computer.folder, computer_folder()));
        }
    }

    /// The computer was removed, and what its browser kept here goes with it.
    pub fn forget_computer(&mut self, name: &str) {
        self.gone.extend(self.computers.extract_if(.., |computer| computer.name == name).map(|computer| computer.folder));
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

/// The other computer whose browser a page is in, by what the page says for
/// its profile: “@” and that one's name.
pub fn computer_of(id: &str) -> Option<&str> {
    id.strip_prefix('@')
}

/// A name as it is kept: on one line, without space around it.
fn clean_name(name: &str) -> String {
    name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_owned()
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
        profiles.sign_out("studio");
        let anew = profiles.computer("studio");
        assert_ne!(anew.folder, studio.folder);
        profiles.forget_computer("Büro PC");
        profiles.forget_computer("nobody");
        let back = Profiles::read(&profiles.text());
        assert_eq!((back.computers, back.gone), (vec![anew], vec![studio.folder, attic.folder]));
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
