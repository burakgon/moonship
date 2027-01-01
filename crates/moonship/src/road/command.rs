//! `moonship link`: by which way this computer and each of the others are
//! connected now, and the relay, for whoever wants one.

use super::computers::{self, Computer};
use super::way::is_relay;
use super::{helper, name_of};
use crate::chat::js::J;
use crate::network::picture::day;
use crate::network::records;
use std::fs;
use std::time::Duration;

const BEGINS: Duration = Duration::from_secs(5);

/// What only a person does, as a program is told that it cannot.
const SETS: &str = "change how the computers and phones here are connected";

pub const HELP: &str = r#"usage: moonship link                 who is connected with this computer now, and by which way
       moonship link --json          the same as JSON
       moonship link remove NAME     a computer that connects to this one does so no more
       moonship link relay URL|off   a relay, for where no direct way leads here
       moonship link mapper on|off   have the router here let others in, where it can

Computers and phones of yours find each other by themselves, in the same
network, over Tailscale, or over the internet where a router lets them. Between
two networks that both let nobody in they need a relay: an iroh-relay on a
server of yours. It carries what it cannot read. None is set."#;

pub fn run(args: &[&str]) -> Result<(), String> {
    match args {
        [] => print!("{}", listed()?),
        ["--json"] => println!("{}", json()?.pretty()),
        ["help" | "--help" | "-h"] => println!("{HELP}"),
        ["keep"] => return helper::keep(),
        ["take", channel] => return super::take::run(channel),
        ["remove", name @ ..] if !name.is_empty() => println!("{}", removed(&name.join(" "))?),
        ["relay", "off"] => println!("{}", sets(|kept| kept.set("relay", ""), "No relay is used.")?),
        ["relay", url] if is_relay(url) => println!("{}", sets(|kept| kept.set("relay", *url), "The relay is used from now on. Each computer needs the same one: run this there, too.")?),
        ["relay", _] => return Err("Give the relay's address as https://relay.example, or off.".into()),
        ["mapper", word @ ("on" | "off")] => {
            let on = *word == "on";
            println!("{}", sets(|kept| kept.set("mapper", on), if on { "The router is asked to let others in." } else { "The router is asked for nothing." })?);
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

/// What `moonship-link` reads as it begins. A field that it does not know
/// stays as it is.
fn kept() -> Result<(std::path::PathBuf, J), String> {
    let file = super::folder().map_err(|e| e.to_string())?.join("settings.json");
    let text = fs::read_to_string(&file).unwrap_or_default();
    Ok((file, J::parse(&text).filter(|kept| matches!(kept, J::Obj(_))).unwrap_or_else(J::obj)))
}

/// The relay that is set here: empty where none is.
pub fn relay() -> String {
    kept().ok().and_then(|(_, kept)| kept.str("relay").map(str::to_owned)).unwrap_or_default()
}

fn sets(change: impl FnOnce(&mut J), says: &str) -> Result<String, String> {
    crate::who::told(Some(std::process::id())).refuse(SETS)?;
    let (file, mut kept) = kept()?;
    change(&mut kept);
    let folder = super::folder().map_err(|e| e.to_string())?;
    super::private(&folder).and_then(|()| super::put(&file, (kept.pretty() + "\n").as_bytes())).map_err(|e| e.to_string())?;
    // It reads them as it begins. Whoever is connected by it comes back.
    if helper::who().is_some() {
        helper::leave();
        helper::ensure(BEGINS);
    }
    Ok(says.to_owned())
}

fn removed(name: &str) -> Result<String, String> {
    crate::who::told(Some(std::process::id())).refuse(SETS)?;
    let all = computers::all().map_err(|e| e.to_string())?;
    let named: Vec<&Computer> = all.iter().filter(|computer| computer.name.eq_ignore_ascii_case(name) || computer.key.starts_with(name) && name.len() >= 8).collect();
    let [computer] = named[..] else {
        return Err(if named.is_empty() { format!("No computer called {name} connects to this one. See moonship link.") } else { format!("More than one is called {name}. Give the first eight digits of its key, as moonship link --json has it.") });
    };
    // As the window calls it, which keeps what its browser left here.
    crate::app::browser_profiles::computer_goes(&format!("@{}", computer.key))?;
    computers::remove(&computer.key).map_err(|e| e.to_string())?;
    Ok(format!("{} does not come in this way any more. Where it still signs in over SSH, take its key out of ~/.ssh/authorized_keys too.", computer.name))
}

/// Nobody is told of a thing that is not there.
const ABSENT: &str = "This Moonship has no moonship-link: computers and phones are connected over SSH.";

fn listed() -> Result<String, String> {
    if !helper::there() {
        return Err(ABSENT.into());
    }
    let standing = helper::who();
    let mut out = String::new();
    let now = records::now();
    match &standing {
        Some(standing) => out.push_str(&format!("This computer answers at port {} (UDP).\n", standing.port)),
        None => out.push_str("Nobody needs it here yet: no phone and no other computer goes this way.\n"),
    }
    let relay = relay();
    if !relay.is_empty() {
        out.push_str(&format!("Relay: {relay}\n"));
    }
    for one in standing.iter().flat_map(|standing| &standing.connected) {
        let name = name_of(&one.key).or_else(|| crate::bridge::named_by_key(&one.key)).unwrap_or_else(|| one.key.chars().take(8).collect());
        out.push_str(&format!("● {name}  {}  {:.1} ms\n", one.by, one.trip as f64 / 1000.));
    }
    let here: Vec<&str> = standing.iter().flat_map(|standing| &standing.connected).map(|one| one.key.as_str()).collect();
    for computer in computers::all().map_err(|e| e.to_string())?.iter().filter(|computer| !here.contains(&computer.key.as_str())) {
        out.push_str(&format!("○ {}  was here last: {}\n", computer.name, day(computer.seen, now, 0)));
    }
    Ok(out)
}

fn json() -> Result<J, String> {
    let computers = computers::all().map_err(|e| e.to_string())?;
    let computers = computers.iter().map(|one| J::obj().with("key", &one.key).with("name", &one.name).with("moonship", &one.moonship).with("added", one.added).with("seen", one.seen));
    let told = J::obj().with("there", helper::there()).with("relay", relay()).with("computers", computers.collect::<Vec<_>>());
    let Some(standing) = helper::who() else { return Ok(told) };
    let connected = standing.connected.iter().map(|one| {
        let name = name_of(&one.key).or_else(|| crate::bridge::named_by_key(&one.key)).unwrap_or_default();
        J::obj().with("key", &one.key).with("name", name).with("by", &one.by).with("ms", one.trip as f64 / 1000.).with("streams", one.streams)
    });
    Ok(told.with("way", standing.way.json()).with("port", u64::from(standing.port)).with("connected", connected.collect::<Vec<_>>()))
}
