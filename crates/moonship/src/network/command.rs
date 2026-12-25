//! `moonship network`: what is connected with what, and a phone given other
//! computers of here or taken off them, by a person at a shell or by an agent
//! in a Terminal. A person's word is done at once. An agent's becomes a
//! question (`asks`), and it is told what a person said to it.

use super::asks::{self, Outcome, Wish};
use super::picture::{Device, Id, Picture, Stands, joined, this};
use super::{Change, change, message, picture as now_as_it_is, records};
use crate::who::{self, Who};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// What only a person does, as a program is told that it cannot.
const RENAMES: &str = "give a phone another name";

/// How long the command waits for a person where nothing else is said, in
/// seconds: less than the two minutes after which many agents end one, so
/// that they still read what it says then.
const WAITS: u64 = 100;

/// The longest it can be told to wait: as long as a question stands.
const LONGEST: u64 = 600;

const LOOKS: Duration = Duration::from_millis(250);

pub const HELP: &str = r#"usage: moonship network                          the computers and phones that are connected here
       moonship network --json                   the same as JSON
       moonship network connect PHONE COMPUTER…  the phone reaches these computers through this one
       moonship network connect PHONE --all      and all others, also one that is added later
       moonship network disconnect PHONE COMPUTER…
       moonship network disconnect PHONE --all
       moonship network rename PHONE NAME

PHONE is its name, or a part of it that only one has. Write a name of several
words in quotes. What an agent in a Terminal wants to connect or disconnect, a
person allows first, in Moonship's window or on a phone: --wait SECONDS says how
long the command waits for that, 100 where nothing is said and 600 at most. The
same command again goes on waiting for the same answer."#;

/// `moonship network …`, but for `network phone`.
pub fn run(args: &[&str]) -> Result<(), String> {
    match args {
        [] => print!("{}", listed(&now_as_it_is())),
        ["--json"] => println!("{}", now_as_it_is().json().pretty()),
        ["help" | "--help" | "-h"] => println!("{HELP}"),
        ["connect", rest @ ..] => println!("{}", asked(rest, true)?),
        ["disconnect", rest @ ..] => println!("{}", asked(rest, false)?),
        ["rename", phone, name @ ..] if !name.is_empty() => println!("{}", renamed(phone, &name.join(" "))?),
        _ => return Err(HELP.into()),
    }
    Ok(())
}

/// The words behind `connect` or `disconnect`, carried out.
fn asked(words: &[&str], connects: bool) -> Result<String, String> {
    let Some(((phone, computers, all), wait)) = read(words) else { return Err(HELP.into()) };
    match carried_out(who::told(Some(std::process::id())), phone, &computers, all, connects, wait)? {
        Told::Done(says) => Ok(says),
        Told::Waits(says) => Err(says),
    }
}

type Words<'a> = (&'a str, Vec<&'a str>, bool);

/// Which phone, which computers or all, and how long to wait.
fn read<'a>(words: &[&'a str]) -> Option<(Words<'a>, u64)> {
    let (mut names, mut all, mut wait) = (Vec::new(), false, WAITS);
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        match word {
            "--all" => all = true,
            "--wait" => wait = words.next()?.parse().ok().filter(|seconds| *seconds <= LONGEST)?,
            _ if word.starts_with("--") => return None,
            _ => names.push(word),
        }
    }
    let (&phone, computers) = names.split_first()?;
    (all == computers.is_empty()).then(|| ((phone, computers.to_vec(), all), wait))
}

/// What came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// It is so now.
    Done(String),
    /// Nobody has answered yet, and somebody may still.
    Waits(String),
}

/// Connects a phone with computers of here, or disconnects it: at once for a
/// person, and for a program once a person has allowed it.
pub fn carried_out(asker: Who, phone: &str, computers: &[&str], all: bool, connects: bool, wait: u64) -> Result<Told, String> {
    let network = now_as_it_is();
    let wish = match wished(&network, phone, computers, all, connects)? {
        Wished::Changes(wish) => wish,
        Wished::IsSo(says) => return Ok(Told::Done(says)),
    };
    let done = done(&network, &wish);
    if asker.person() {
        super::allowed(&wish)?;
        return Ok(Told::Done(done));
    }
    // Where Moonship could not tell who asks, nobody could tell the person
    // either.
    if matches!(asker, Who::Silent | Who::Older) {
        return Err(asker.refusal(if connects { "connect a phone" } else { "disconnect a phone" }));
    }
    let (by, project) = asker.terminal().map_or_else(|| (String::new(), String::new()), works);
    let by = if by.is_empty() { "A program".to_owned() } else { by };
    let id = asks::ask(&by, &project, &wish)?;
    let ends = Instant::now() + Duration::from_secs(wait);
    loop {
        match asks::stands(id) {
            asks::Stands::Answered(Outcome::Allowed) => return Ok(Told::Done(done)),
            asks::Stands::Answered(Outcome::Refused) => return Err("A person said no. Do not ask for this again within ten minutes, and then only if they want it.".into()),
            asks::Stands::Answered(Outcome::Failed(why)) => return Err(why),
            asks::Stands::Over => {
                asks::ends();
                return Err("Nobody answered within ten minutes. Nothing was changed.".into());
            }
            asks::Stands::Waits(until) if Instant::now() >= ends => {
                let minutes = until.saturating_sub(records::now()).div_ceil(60).max(1);
                let still = if minutes == 1 { "one more minute".to_owned() } else { format!("{minutes} more minutes") };
                return Ok(Told::Waits(format!("Nobody has answered yet. The question stands for {still} in Moonship on {} and on each phone that is here. Ask again with the same words to go on waiting.", this())));
            }
            asks::Stands::Waits(_) => std::thread::sleep(LOOKS),
        }
    }
}

/// What the agent in a Terminal is called, and the project it works in: for
/// the person who is asked.
fn works(terminal: u32) -> (String, String) {
    let app = crate::directory::live().ok().and_then(|live| live.into_iter().find(|agent| agent.terminal == terminal)).map(|agent| agent.app);
    let title = app.map(|app| crate::agents::Agent::offered(&app).map_or(app.clone(), |agent| agent.title().to_owned()));
    let project = crate::directory::places().remove(&terminal).map(|place| place.project);
    let shown = |words: Option<String>| message::said(&words.unwrap_or_default(), message::NAME);
    (shown(title), shown(project))
}

enum Wished {
    Changes(Wish),
    /// There is nothing to change: why, as a sentence.
    IsSo(String),
}

/// What is to change, by the names that were said.
fn wished(network: &Picture, phone: &str, computers: &[&str], all: bool, connects: bool) -> Result<Wished, String> {
    let phone = named(network, phone)?;
    let Id::Phone(id) = &phone.id else { return Err(format!("{} is no phone.", phone.name)) };
    if phone.older {
        return Err(format!("Update Moonship on {} first: its app reaches only the computers that it is connected with itself.", phone.name));
    }
    let name = |device: &&Device| match &device.id {
        Id::Computer(name) => Some(name.clone()),
        _ => None,
    };
    let has: Vec<String> = network.with(&phone.id).iter().filter_map(name).collect();
    let every: Vec<String> = network.computers().filter_map(|device| name(&device)).collect();
    let wish = |adds: Vec<String>, leaves: Vec<String>, all: bool| Wished::Changes(Wish { phone: id.clone(), adds, leaves, all });
    if all {
        return Ok(match connects {
            true if phone.all => Wished::IsSo(format!("{} has all computers already.", phone.name)),
            true => wish(every.into_iter().filter(|name| !has.contains(name)).collect(), Vec::new(), true),
            false if has.is_empty() => Wished::IsSo(format!("{} is connected only with {} already.", phone.name, this())),
            false => wish(Vec::new(), has, false),
        });
    }
    let mut wants = Vec::new();
    for said in computers {
        let computer = computer(network, said)?;
        match &computer.id {
            Id::Computer(name) if wants.contains(name) => {}
            Id::Computer(name) => wants.push(name.clone()),
            _ if connects => return Err(format!("{} is connected with {} already. Name another computer of it.", phone.name, this())),
            _ => return Err(format!("Only a person takes {} off {}, in Settings › Computers and Phones.", this(), phone.name)),
        }
    }
    wants.retain(|name| has.contains(name) != connects);
    let said: Vec<&str> = computers.to_vec();
    Ok(match (wants.is_empty(), connects) {
        (true, true) => Wished::IsSo(format!("{} has {} already.", phone.name, joined(&said))),
        (true, false) => Wished::IsSo(format!("{} does not have {}.", phone.name, joined(&said))),
        (false, true) => wish(wants, Vec::new(), false),
        (false, false) => wish(Vec::new(), wants, false),
    })
}

/// What is so once it is done.
fn done(network: &Picture, wish: &Wish) -> String {
    let phone = network.device(&Id::Phone(wish.phone.clone())).map_or("The phone", |phone| phone.name.as_str());
    let names = |names: &[String]| joined(&names.iter().map(String::as_str).collect::<Vec<_>>());
    if wish.all {
        format!("{phone} has all computers of {} now, also one that is added later.", this())
    } else if wish.leaves.is_empty() {
        format!("{phone} has {} now.", names(&wish.adds))
    } else {
        format!("{phone} no longer has {}.", names(&wish.leaves))
    }
}

/// The phone that is meant: by its whole name, or by a part that only one
/// has, in whatever case.
fn named<'a>(network: &'a Picture, said: &str) -> Result<&'a Device, String> {
    let phones: Vec<&Device> = network.phones().collect();
    let names: Vec<&str> = phones.iter().map(|phone| phone.name.as_str()).collect();
    if phones.is_empty() {
        return Err(match &network.unread {
            Some(why) => why.clone(),
            None => format!("No phone is connected with {} itself. What one reaches through another computer is changed on that one.", this()),
        });
    }
    let wanted = said.trim().to_lowercase();
    if wanted == "this" {
        // A person writes from one that is here. The question names it, so
        // that they see which one is meant.
        let here: Vec<&Device> = phones.iter().copied().filter(|phone| phone.stands == Stands::Present).collect();
        return match (&phones[..], &here[..]) {
            ([phone], _) | (_, [phone]) => Ok(phone),
            _ => Err(format!("Moonship cannot tell from which phone the person writes. There are {}: ask which one they mean.", joined(&names))),
        };
    }
    if let Some(phone) = phones.iter().find(|phone| phone.name.to_lowercase() == wanted) {
        return Ok(phone);
    }
    let fits: Vec<&Device> = phones.iter().copied().filter(|phone| !wanted.is_empty() && phone.name.to_lowercase().contains(&wanted)).collect();
    match fits[..] {
        [phone] => Ok(phone),
        [] => Err(format!("No phone here is called {said}. {} Write a name of several words in quotes.", there(&names))),
        _ => Err(format!("{said} could be {}: say which.", joined(&fits.iter().map(|phone| phone.name.as_str()).collect::<Vec<_>>()))),
    }
}

/// The computer that is meant, by its name.
fn computer<'a>(network: &'a Picture, said: &str) -> Result<&'a Device, String> {
    let wanted = said.trim().to_lowercase();
    network.computers().find(|computer| computer.name.to_lowercase() == wanted).ok_or_else(|| {
        let names: Vec<&str> = network.computers().filter(|computer| computer.id != Id::Here).map(|computer| computer.name.as_str()).collect();
        match names[..] {
            [] => format!("No other computer is connected with {} yet.", this()),
            _ => format!("No computer here is called {said}. {}", there(&names)),
        }
    })
}

fn there(names: &[&str]) -> String {
    match names {
        [one] => format!("There is only {one}."),
        _ => format!("There are {}.", joined(names)),
    }
}

fn renamed(phone: &str, name: &str) -> Result<String, String> {
    who::told(Some(std::process::id())).refuse(RENAMES)?;
    let network = now_as_it_is();
    let phone = named(&network, phone)?;
    let name = message::said(name, message::NAME);
    if name.is_empty() {
        return Err("That is no name a phone can have.".into());
    }
    change(Change::Rename(phone.id.clone(), name.clone()))?;
    Ok(format!("{} is called {name} now.", phone.name))
}

/// The list for a person to read.
fn listed(network: &Picture) -> String {
    let now = records::now();
    let offset = crate::sys::utc_offset(now);
    let stands = |device: &Device| if device.why.is_empty() { device.quiet(now, offset) } else { device.why.clone() };
    let mut out = String::new();
    let wide = network.devices.iter().map(|device| device.name.chars().count()).max().unwrap_or(0);
    let row = |name: &str, says: &str| format!("  {name}{}  {says}\n", " ".repeat(wide.saturating_sub(name.chars().count())));
    out.push_str("Computers\n");
    for computer in network.computers() {
        out.push_str(&row(&computer.name, &stands(computer)));
    }
    if let Some(why) = &network.unread {
        let _ = writeln!(out, "\n{why}");
    }
    if network.phones().next().is_some() {
        out.push_str("\nPhones\n");
    }
    for phone in network.phones() {
        let with: Vec<&str> = network.with(&phone.id).into_iter().filter(|device| device.id != Id::Here).map(|device| device.name.as_str()).collect();
        let reaches = match (phone.all, with.is_empty()) {
            (true, _) => ", with all computers".to_owned(),
            (_, true) => String::new(),
            _ => format!(", with {}", joined(&with)),
        };
        out.push_str(&row(&phone.name, &format!("{}{reaches}", stands(phone))));
    }
    for ask in &network.asks {
        let project = if ask.project.is_empty() { String::new() } else { format!(" in {}", ask.project) };
        let _ = writeln!(out, "\n{}{project} waits for a person to allow this: {}.", ask.by, network.asked(ask));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::picture::{How, Kind, Line};
    use super::*;

    fn device(id: Id, name: &str, kind: Kind, stands: Stands) -> Device {
        Device { id, former: None, name: name.into(), kind, stands, why: String::new(), system: String::new(), moonship: String::new(), all: false, older: false, ssh: false, undecided: false }
    }

    fn phone(id: &str, name: &str) -> Device {
        device(Id::Phone(id.into()), name, Kind::Phone, Stands::Present)
    }

    /// This computer, two others, and phones of which the first has studio.
    fn network(phones: &[&str]) -> Picture {
        let computer = |name: &str| device(Id::Computer(name.into()), name, Kind::Desktop, Stands::Online);
        let mut devices = vec![device(Id::Here, "MacBook Pro", Kind::Laptop, Stands::Here), computer("studio"), computer("pc")];
        let mut lines = vec![Line { ends: [Id::Here, Id::Computer("studio".into())], how: How::InUse }, Line { ends: [Id::Here, Id::Computer("pc".into())], how: How::InUse }];
        for (at, name) in phones.iter().enumerate() {
            let phone = phone(&at.to_string(), name);
            lines.push(Line { ends: [phone.id.clone(), Id::Here], how: How::Idle });
            if at == 0 {
                lines.push(Line { ends: [phone.id.clone(), Id::Computer("studio".into())], how: How::Idle });
            }
            devices.push(phone);
        }
        Picture { revision: 1, devices, lines, ..Picture::default() }
    }

    fn wish(network: &Picture, phone: &str, computers: &[&str], all: bool, connects: bool) -> Result<Wish, String> {
        match wished(network, phone, computers, all, connects)? {
            Wished::Changes(wish) => Ok(wish),
            Wished::IsSo(says) => Err(says),
        }
    }

    #[test]
    fn a_phone_is_meant_by_its_name_by_a_part_that_only_one_has_and_never_by_a_guess() {
        let network = network(&["iPhone 17 Pro", "iPhone 17 Pro 2", "Pixel 10"]);
        let found = |said: &str| named(&network, said).map(|phone| phone.name.as_str());
        assert_eq!(found("iphone 17 pro"), Ok("iPhone 17 Pro"));
        assert_eq!(found("pixel"), Ok("Pixel 10"));
        assert_eq!(found("Pro 2"), Ok("iPhone 17 Pro 2"));
        assert_eq!(found("iPhone").unwrap_err(), "iPhone could be iPhone 17 Pro and iPhone 17 Pro 2: say which.");
        assert!(found("Galaxy").unwrap_err().contains("There are iPhone 17 Pro, iPhone 17 Pro 2 and Pixel 10."));
        assert!(found("").is_err());
        // Which one a person holds is not to be guessed among several that
        // are here.
        assert!(found("this").unwrap_err().starts_with("Moonship cannot tell"));
        let mut one = network.clone();
        for phone in one.devices.iter_mut().filter(|device| device.kind.held() && device.name != "Pixel 10") {
            phone.stands = Stands::Seen(5);
        }
        assert_eq!(named(&one, "this").map(|phone| phone.name.as_str()), Ok("Pixel 10"));
        assert_eq!(named(&self::network(&["Pixel 10"]), "this").map(|phone| phone.name.clone()), Ok("Pixel 10".into()));
        assert!(named(&self::network(&[]), "Pixel").unwrap_err().starts_with("No phone is connected"));
    }

    #[test]
    fn only_what_is_not_so_already_is_asked_for() {
        let network = network(&["iPhone 17 Pro", "Pixel 10"]);
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        assert_eq!(wish(&network, "iPhone", &["pc", "studio", "PC"], false, true), Ok(Wish { phone: "0".into(), adds: names(&["pc"]), ..Wish::default() }));
        assert_eq!(wish(&network, "iPhone", &[], true, true), Ok(Wish { phone: "0".into(), adds: names(&["pc"]), all: true, ..Wish::default() }));
        assert_eq!(wish(&network, "iPhone", &["studio"], false, false), Ok(Wish { phone: "0".into(), leaves: names(&["studio"]), ..Wish::default() }));
        assert_eq!(wish(&network, "iPhone", &[], true, false), Ok(Wish { phone: "0".into(), leaves: names(&["studio"]), ..Wish::default() }));
        assert_eq!(wish(&network, "iPhone", &["studio"], false, true).unwrap_err(), "iPhone 17 Pro has studio already.");
        assert_eq!(wish(&network, "Pixel", &["studio", "pc"], false, false).unwrap_err(), "Pixel 10 does not have studio and pc.");
        assert!(wish(&network, "iPhone", &["attic"], false, true).unwrap_err().ends_with("There are studio and pc."));
        // This computer is the phone's own way in: nobody takes that by a
        // command, nor is it given twice.
        for connects in [true, false] {
            assert!(wish(&network, "iPhone", &["MacBook Pro"], false, connects).is_err());
        }
        // An older app could not use what it would get.
        let mut older = network.clone();
        older.devices.last_mut().unwrap().older = true;
        assert!(wish(&older, "Pixel", &["studio"], false, true).unwrap_err().starts_with("Update Moonship on Pixel 10 first"));
    }

    #[test]
    fn a_command_says_a_phone_and_computers_or_all_of_them() {
        assert_eq!(read(&["iPhone 17 Pro", "studio", "pc"]), Some((("iPhone 17 Pro", vec!["studio", "pc"], false), WAITS)));
        assert_eq!(read(&["--wait", "30", "Pixel", "--all"]), Some((("Pixel", vec![], true), 30)));
        for other in [&[][..], &["Pixel"], &["Pixel", "studio", "--all"], &["--all"], &["Pixel", "--everything"], &["Pixel", "pc", "--wait"], &["Pixel", "pc", "--wait", "601"]] {
            assert_eq!(read(other), None, "{other:?}");
        }
    }

    #[test]
    fn a_person_reads_who_is_connected_with_what() {
        let mut network = network(&["iPhone 17 Pro", "Pixel 10"]);
        network.devices[2].why = "pc does not answer.".into();
        network.devices.last_mut().unwrap().all = true;
        let here = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
        assert_eq!(listed(&network), format!("Computers\n  MacBook Pro    {here}\n  studio         Online\n  pc             pc does not answer.\n\nPhones\n  iPhone 17 Pro  Online, with studio\n  Pixel 10       Online, with all computers\n"));
    }
}
