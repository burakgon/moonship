//! Which of the browser's profiles an agent works in (ADR-0088). The Core of
//! the computer an agent runs on knows who asks for a page, and what the
//! person said of that one, from the file of that computer's profiles
//! (`browser_profiles`): both go along with what is asked (`Asker`). The
//! window that has the pages holds to it here, before the browser hears of
//! anything ([`judge`]): once for the browsers of every platform, and for the
//! agents of every computer.
use super::browser_profiles::{Agents, DEFAULT, Profiles, said, there};
use crate::chat::js::J;

/// A profile, as whoever asks may know of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub id: String,
    pub name: String,
    pub colour: usize,
    pub allowed: bool,
}

/// Who asks for a page, and what of the browser is theirs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asker {
    /// An agent's account, `""` where nobody knows it; none for a person at a
    /// shell, who may use everything.
    pub key: Option<String>,
    /// The agent's name, as a person reads it.
    pub title: String,
    /// Where a page it opens opens; none where no profile is open to it.
    pub opens: Option<String>,
    pub profiles: Vec<Offered>,
    /// Why nobody can say now what is open to it.
    pub why: Option<String>,
}

/// What becomes of what an agent asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The browser is asked that.
    Ask(Vec<String>),
    /// It is answered so at once.
    Told(String),
    /// It may not, for these reasons; and the profile that is not open to it,
    /// where the person can open that.
    Refused(String, Option<String>),
}

/// What a person did on a page for an agent to have: a note with its picture,
/// and the elements they pointed at.
const HANDED: [&str; 4] = ["feedback", "attachment", "elements", "picked"];

impl Asker {
    /// Who asks in a Terminal of the project at `root`, by the profiles of its
    /// computer.
    pub fn of(profiles: &Profiles, key: Option<&str>, title: &str, root: &str) -> Asker {
        let offered = |id: String| Offered { name: profiles.name(&id), colour: profiles.find(&id).map_or(0, |profile| profile.colour), allowed: key.is_none_or(|key| profiles.allows(&id, key)), id };
        let opens = profiles.opens_in(key, root);
        let why = profiles.cannot().filter(|_| key.is_some() || opens.is_none());
        Asker { key: key.map(str::to_owned), title: title.to_owned(), opens, profiles: profiles.ids().into_iter().map(offered).collect(), why }
    }

    /// Whoever asks on a computer whose Moonship says nothing of this: all its
    /// pages are in one profile, and open to all.
    pub fn of_before() -> Asker {
        let only = Offered { id: DEFAULT.into(), name: "Default".into(), colour: 0, allowed: true };
        Asker { key: None, title: String::new(), opens: Some(DEFAULT.into()), profiles: vec![only], why: None }
    }

    pub fn told(&self) -> String {
        let row = |of: &Offered| J::obj().with("id", of.id.as_str()).with("name", of.name.as_str()).with("colour", of.colour).with("allowed", of.allowed);
        let mut told = J::obj().with("title", self.title.as_str()).with("profiles", J::Arr(self.profiles.iter().map(row).collect()));
        for (name, said) in [("key", &self.key), ("opens", &self.opens), ("why", &self.why)] {
            if let Some(said) = said {
                told.set(name, said.as_str());
            }
        }
        told.text()
    }

    pub fn read(told: &[u8]) -> Option<Asker> {
        let told = J::parse(std::str::from_utf8(told).ok()?)?;
        let text = |of: &J, key: &str| of.str(key).unwrap_or_default().to_owned();
        let row = |row: &J| Offered { id: text(row, "id"), name: text(row, "name"), colour: row.num("colour").unwrap_or_default() as usize, allowed: row.flag("allowed") };
        let said = |key: &str| told.str(key).map(str::to_owned);
        Some(Asker { key: said("key"), title: text(&told, "title"), opens: said("opens"), profiles: told.arr("profiles").iter().map(row).collect(), why: said("why") })
    }

    pub fn find(&self, id: &str) -> Option<&Offered> {
        self.profiles.iter().find(|of| of.id == id)
    }

    /// Whether it may use profile `id` of its computer: one that the computer
    /// did not name only a person may.
    pub fn may(&self, id: &str) -> bool {
        self.find(id).map_or(self.key.is_none(), |of| of.allowed)
    }

    fn named(&self, name: &str) -> Option<&Offered> {
        self.find(name).or_else(|| self.profiles.iter().find(|of| of.name.eq_ignore_ascii_case(name)))
    }

    /// The names of those it may use, for a sentence.
    fn open(&self) -> String {
        let open: Vec<String> = self.profiles.iter().filter(|of| of.allowed).map(|of| of.name.clone()).collect();
        crate::versions::and(&open)
    }

    /// What it reads where a profile is the person's or another agent's.
    fn closed(&self, of: &Offered) -> String {
        match self.open() {
            open if open.is_empty() => format!("The user has not opened a browser profile to you. Tell them what you need a page for: they choose under Agents in Settings > Browser, on {}.", of.name),
            open => format!("{} is a browser profile the user keeps for others. Work in {open}: moonship browser open --profile NAME <url>. If the task needs {}, tell the user why: they choose under Agents in Settings > Browser.", of.name, of.name),
        }
    }
}

/// What becomes of `args`, which `asker` asks of the browser of `computer`,
/// `""` for this one. `profile_of` gives the profile that the page of a word
/// is in, as the page says it: nothing where that is no page of theirs.
pub fn judge(asker: &Asker, computer: &str, args: &[String], profile_of: impl FnOnce(&str) -> String) -> Verdict {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let as_asked = || Verdict::Ask(args.to_vec());
    match words[..] {
        ["profiles" | "open", ..] if let Some(why) = &asker.why => Verdict::Refused(why.clone(), None),
        ["profiles"] => Verdict::Told(asker.rows()),
        ["open", ref options @ .., url] => {
            let Some((background, named)) = options_of(options) else { return as_asked() };
            let profile = match named {
                Some(name) => match asker.named(name) {
                    Some(of) => Some(of),
                    None => return Verdict::Refused(format!("No browser profile is called “{name}”. Yours are {}.", asker.open()), None),
                },
                None => asker.opens.as_deref().and_then(|id| asker.find(id)),
            };
            match profile {
                Some(of) if of.allowed => {
                    let profile = said(computer, &of.id);
                    let said = ["open"].into_iter().chain(background.then_some("--background")).chain(["--profile", &profile, url]);
                    Verdict::Ask(said.map(str::to_owned).collect())
                }
                Some(of) => Verdict::Refused(asker.closed(of), Some(of.id.clone())),
                None => match asker.find(DEFAULT) {
                    Some(of) => Verdict::Refused(asker.closed(of), Some(DEFAULT.into())),
                    None => as_asked(),
                },
            }
        }
        [op, page, ..] if !HANDED.contains(&op) => {
            let profile = profile_of(page);
            let id = there(&profile).1;
            if profile.is_empty() || asker.may(id) {
                return as_asked();
            }
            if let Some(why) = &asker.why {
                return Verdict::Refused(why.clone(), None);
            }
            let gone = Offered { id: id.to_owned(), name: "That".into(), colour: 0, allowed: false };
            let of = asker.find(id).unwrap_or(&gone);
            Verdict::Refused(format!("That page is not yours. {}", asker.closed(of)), Some(of.id.clone()).filter(|id| asker.find(id).is_some()))
        }
        _ => as_asked(),
    }
}

/// Whether a page opens behind, and the profile named, of what stands before
/// the address, in any order: none where it does not read.
fn options_of<'a>(options: &[&'a str]) -> Option<(bool, Option<&'a str>)> {
    let (mut background, mut named) = (false, None);
    let mut left = options.iter();
    while let Some(option) = left.next() {
        match *option {
            "--background" if !background => background = true,
            "--profile" if named.is_none() => named = Some(*left.next()?),
            _ => return None,
        }
    }
    Some((background, named))
}

impl Asker {
    /// What `moonship browser profiles` prints: each with whether its pages
    /// are open to who asks, and whether that one's open there.
    fn rows(&self) -> String {
        let row = |of: &Offered| J::obj().with("id", of.id.as_str()).with("name", of.name.as_str()).with("allowed", of.allowed).with("default", self.opens.as_ref() == Some(&of.id));
        let (mut open, closed): (Vec<&Offered>, Vec<&Offered>) = self.profiles.iter().partition(|of| of.allowed);
        open.sort_by_key(|of| self.opens.as_ref() != Some(&of.id));
        J::Arr(open.into_iter().chain(closed).map(row).collect()).text()
    }

    /// The rows of a list of pages as whoever asks may read them. Of a page in
    /// a profile that is not open to it a row says that and no more: neither
    /// its title nor its address. `in` is the profile as the browser has it.
    pub fn lists(&self, told: Vec<u8>) -> Vec<u8> {
        let Some(J::Arr(rows)) = std::str::from_utf8(&told).ok().and_then(J::parse) else { return told };
        let mut text = J::Arr(rows.into_iter().map(|row| self.row(row)).collect()).text();
        text.push_str(if told.ends_with(b"\n") { "\n" } else { "" });
        text.into_bytes()
    }

    pub fn row(&self, mut row: J) -> J {
        let Some(J::Str(profile)) = row.remove("in") else { return row };
        let id = there(&profile).1;
        let name = self.find(id).map(|of| of.name.clone());
        if self.may(id) {
            if let Some(name) = name {
                row.set("profile", name);
            }
            return row;
        }
        let kept = |key: &str| row.get(key).cloned().unwrap_or_default();
        J::obj().with("page", kept("page")).with("profile", name.unwrap_or_else(|| "Another Profile".into())).with("allowed", false)
    }
}

/// Who may use a profile, as a person reads it: `title` gives the name of an
/// account.
pub fn read_out(agents: &Agents, title: impl Fn(&str) -> String) -> String {
    let named = |keys: &[String]| crate::versions::and(&keys.iter().map(|key| title(key)).collect::<Vec<_>>());
    match agents {
        Agents::But(none) if none.is_empty() => "Every Agent".into(),
        Agents::But(none) => format!("All but {}", named(none)),
        Agents::Only(some) if some.is_empty() => "Only You".into(),
        Agents::Only(some) => named(some),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::browser_profiles::PRIVATE;

    fn args(words: &str) -> Vec<String> {
        words.split(' ').map(str::to_owned).collect()
    }

    /// Default for all, Work for Codex alone, and Bank for the person.
    fn profiles() -> (Profiles, String, String) {
        let mut profiles = Profiles::read("");
        let (work, bank) = (profiles.add("Work").unwrap(), profiles.add("Bank").unwrap());
        profiles.set_agents(&work, Agents::Only(vec!["codex".into()]));
        profiles.set_agents(&bank, Agents::Only(Vec::new()));
        (profiles, work, bank)
    }

    #[test]
    fn a_page_opens_only_in_a_profile_that_is_open_to_who_asks() {
        let (mut profiles, work, bank) = profiles();
        let url = "https://example.com/";
        let opens = |profiles: &Profiles, key: Option<&str>, computer: &str, words: &str| judge(&Asker::of(profiles, key, "", "/site"), computer, &args(words), |_| unreachable!());
        let asks = |words: String| Verdict::Ask(args(&words));
        assert_eq!(opens(&profiles, Some("claude"), "", &format!("open {url}")), asks(format!("open --profile default {url}")));
        assert_eq!(opens(&profiles, Some("codex"), "studio", &format!("open --profile work --background {url}")), asks(format!("open --background --profile @studio/{work} {url}")));
        assert_eq!(opens(&profiles, Some("codex"), "studio", &format!("open {url}")), asks(format!("open --profile @studio {url}")));
        let Verdict::Refused(why, Some(of)) = opens(&profiles, Some("claude"), "", &format!("open --profile Work {url}")) else { panic!("it opened") };
        assert!(of == work && why.contains("Work in Default and Private"), "{why}");
        assert_eq!(opens(&profiles, Some("claude"), "", &format!("open --profile Shop {url}")), Verdict::Refused("No browser profile is called “Shop”. Yours are Default and Private.".into(), None));
        // A person at a shell has them all.
        assert_eq!(opens(&profiles, None, "", &format!("open --profile Bank {url}")), asks(format!("open --profile {bank} {url}")));
        // What the project says goes for whoever may, and an agent's own word
        // goes first.
        profiles.set_project("local", "/site", Some(&work));
        assert_eq!(opens(&profiles, Some("claude"), "", &format!("open {url}")), asks(format!("open --profile default {url}")));
        assert_eq!(opens(&profiles, Some("codex"), "", &format!("open {url}")), asks(format!("open --profile {work} {url}")));
        profiles.set_opens("codex", Some(PRIVATE));
        assert_eq!(opens(&profiles, Some("codex"), "", &format!("open {url}")), asks(format!("open --profile private {url}")));
        // One that nobody knows has what is open to every agent.
        profiles.set_agents(DEFAULT, Agents::But(vec!["pi".into()]));
        assert_eq!(opens(&profiles, Some(""), "", &format!("open {url}")), asks(format!("open --profile private {url}")));
        profiles.set_agents(PRIVATE, Agents::Only(Vec::new()));
        let Verdict::Refused(why, Some(of)) = opens(&profiles, Some("pi"), "", &format!("open {url}")) else { panic!("it opened") };
        assert!(of == DEFAULT && why.starts_with("The user has not opened a browser profile to you."), "{why}");
        // What does not read the browser itself says.
        assert_eq!(opens(&profiles, Some("pi"), "", &format!("open --quick {url}")), asks(format!("open --quick {url}")));
    }

    /// Where nobody can say what is open to it, an agent reads why, and the
    /// person is not asked to open it: that could not be kept.
    #[test]
    fn nothing_opens_as_long_as_it_cannot_be_read_what_is_open_to_whom() {
        let later = Profiles::read("moonship browser profiles 2\nprofile\tp1\t0\tProfile-p1\tWork\nagents\tp1\tonly\tcodex\n");
        let why = later.cannot().unwrap();
        let asker = Asker::of(&later, Some("codex"), "Codex", "");
        let asker = Asker::read(asker.told().as_bytes()).unwrap();
        for words in ["profiles", "open https://example.com/", "open --profile Work https://example.com/", "text 4"] {
            assert_eq!(judge(&asker, "", &args(words), |_| "p1".into()), Verdict::Refused(why.clone(), None), "{words}");
        }
        // The person's own pages are where they were.
        let person = Asker::of(&later, None, "", "");
        assert_eq!(judge(&person, "", &args("open https://example.com/"), |_| unreachable!()), Verdict::Ask(args("open --profile default https://example.com/")));
    }

    #[test]
    fn a_page_of_a_closed_profile_does_nothing_and_tells_nothing_but_what_was_handed_over() {
        let (profiles, work, bank) = profiles();
        let asker = Asker::of(&profiles, Some("codex"), "Codex", "");
        assert_eq!(Asker::read(asker.told().as_bytes()), Some(asker.clone()));
        let of = |profile: &str, words: &str| judge(&asker, "", &args(words), |page| if page == "9" { String::new() } else { profile.to_owned() });
        for words in ["text 4", "click current #save", "close 4", "record 4 start"] {
            assert_eq!(of(&work, words), Verdict::Ask(args(words)));
            assert!(matches!(of(&bank, words), Verdict::Refused(why, Some(of)) if of == bank && why.contains("Bank is a browser profile the user keeps for others.")), "{words}");
        }
        for words in ["feedback 4", "attachment 4 1", "elements 4", "picked 4", "text 9", "list"] {
            assert_eq!(of(&bank, words), Verdict::Ask(args(words)));
        }
        // The same of a page here that is in the browser of its computer.
        assert!(matches!(of(&said("studio", &bank), "text 4"), Verdict::Refused(..)));
        assert_eq!(of(&said("studio", &work), "text 4"), Verdict::Ask(args("text 4")));

        let row = |page: u64, profile: &str| J::obj().with("page", page).with("title", "Balance").with("url", "https://example.com/").with("in", profile);
        let told = J::Arr(vec![row(1, DEFAULT), row(2, &bank), row(3, &said("studio", &work)), row(4, "p0")]).text();
        let listed = String::from_utf8(asker.lists(told.into_bytes())).unwrap();
        let open = |page: u64, name: &str| format!(r#"{{"page":{page},"title":"Balance","url":"https://example.com/","profile":"{name}"}}"#);
        assert_eq!(listed, format!(r#"[{},{{"page":2,"profile":"Bank","allowed":false}},{},{{"page":4,"profile":"Another Profile","allowed":false}}]"#, open(1, "Default"), open(3, "Work")));
        let Verdict::Told(rows) = of("", "profiles") else { panic!() };
        assert!(rows.starts_with(r#"[{"id":"default","name":"Default","allowed":true,"default":true},{"id":"private","name":"Private","allowed":true,"default":false}"#) && rows.contains(r#""name":"Bank","allowed":false"#), "{rows}");
    }

    #[test]
    fn who_may_use_a_profile_is_read_out_by_name() {
        let title = |key: &str| if key == "codex" { "Codex".to_owned() } else { "Claude Code · Work".to_owned() };
        let every = Agents::default();
        assert_eq!(read_out(&every, title), "Every Agent");
        assert_eq!(read_out(&every.with("codex", false), title), "All but Codex");
        assert_eq!(every.with("codex", false).with("codex", true), every);
        let none = Agents::Only(Vec::new());
        assert_eq!(read_out(&none, title), "Only You");
        assert_eq!(read_out(&none.with("codex", true).with("claude@work", true), title), "Codex and Claude Code · Work");
    }
}
