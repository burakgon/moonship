//! A server of one computer's list as another computer is given it: read whole
//! where it is, with what of it may be a key and what is a place of its own
//! computer, and whether two computers have the same. Nothing goes anywhere
//! by itself (ADR 0063): the page and `moonship mcp copy` ask for it, and a
//! key goes with a person's yes of that moment alone.
//!
//! No sentence of this file says a value. What is kept of a server to compare
//! it by are numbers made with a seed of this run of Moonship, which say
//! nothing to anybody else.

use super::{Runs, Server, refers, shown, told};
use crate::chat::js::J;
use crate::versions::and;
use std::hash::{BuildHasher, RandomState};
use std::sync::OnceLock;

/// How often a server is read anew that is changed while it is read.
const READS: usize = 3;
const NO_ANSWER: &str = "That computer did not answer.";

/// The server called `name` whole, by the words that `ask` asks its computer:
/// also each value that is told only to an eye. All of it is of one revision.
pub fn read(name: &str, ask: &mut dyn FnMut(&[&str]) -> Result<String, String>) -> Result<Server, String> {
    let entry = |ask: &mut dyn FnMut(&[&str]) -> Result<String, String>| ask(&["entry", name]).and_then(|text| told::Entry::parse(&text).ok_or_else(|| NO_ANSWER.to_owned()));
    let mut now = entry(ask)?;
    for _ in 0..READS {
        let mut server = Server::new(&now.name, if now.url.is_empty() { Runs::Command(now.command.clone()) } else { Runs::Address(now.url.clone()) });
        server.revision = now.revision;
        let (mut hides, mut why) = (false, None);
        for (name, value) in &now.values {
            let value = match value {
                Some(value) => value.clone(),
                None => {
                    hides = true;
                    match ask(&["value", &server.name, name]).and_then(|text| J::parse(&text).and_then(|told| told.str("value").map(str::to_owned)).ok_or_else(|| NO_ANSWER.to_owned())) {
                        Ok(value) => {
                            // One that nothing but its person hid. An empty one
                            // has nothing to hide.
                            if !value.is_empty() && !server.hides(name, &value) {
                                server.hidden.push(name.clone());
                            }
                            value
                        }
                        Err(refused) => {
                            why = Some(refused);
                            break;
                        }
                    }
                }
            };
            server.values.push((name.clone(), value));
        }
        if !hides {
            return Ok(server);
        }
        let again = entry(ask)?;
        match why {
            None if again.revision == server.revision => return Ok(server),
            Some(why) if again.revision == server.revision => return Err(why),
            _ => now = again,
        }
    }
    Err(super::changed_elsewhere(&now.name))
}

/// What a computer is called in an address of the network it is in, as
/// `studio.local`: `local` is this one.
pub fn called(computer: &str) -> Vec<String> {
    let names = match computer {
        "local" => crate::sys::host_name().into_iter().collect(),
        _ => crate::bridge::reached_by(computer).map(|(address, _)| address).into_iter().chain([computer.to_owned()]).collect::<Vec<_>>(),
    };
    let first = |name: &String| name.rsplit('@').next().and_then(|host| host.split('.').next()).map(str::to_lowercase).filter(|host| !host.is_empty());
    names.iter().filter_map(first).map(|host| format!("{host}.local")).collect()
}

/// `server` as another computer is told it: its program by its name alone,
/// since the place of one is of its own computer, and each key left empty
/// but `with` them.
fn given(server: &Server, keys: bool) -> Server {
    let mut given = server.clone();
    match &mut given.runs {
        Runs::Command(words) => {
            if !keys && let Some(without) = shown::command_without_keys(words) {
                *words = without;
            }
            if let Some((_, name)) = words.first().and_then(|program| placed(program)) {
                words[0] = name;
            }
        }
        Runs::Address(address) => {
            if !keys && let Some(without) = shown::address_without_keys(address) {
                *address = without;
            }
        }
    }
    if !keys {
        for (name, value) in &mut given.values {
            if may_be_a_key(server, name, value) {
                value.clear();
            }
        }
    }
    given
}

/// A program that is given by its place, and the name it has there.
fn placed(program: &str) -> Option<(String, String)> {
    let name = program.rsplit('/').next().filter(|name| !name.is_empty())?;
    program.starts_with(['/', '~']).then(|| (program.to_owned(), name.to_owned()))
}

/// Whether the value of `name` may be a key: dots stand for it on the page,
/// and it says more than which variable the key is in.
fn may_be_a_key(server: &Server, name: &str, value: &str) -> bool {
    !value.is_empty() && !refers(value) && server.hides(name, value)
}

/// What `mcp add` is told of `server` for another computer.
pub fn said(server: &Server, keys: bool) -> J {
    let said = given(server, keys).said();
    if server.hidden.is_empty() { said } else { said.with("hidden", hides(server.hidden.iter(), true)) }
}

fn hides<'a>(names: impl Iterator<Item = &'a String>, hide: bool) -> J {
    J::Obj(names.map(|name| (name.clone(), J::Bool(hide))).collect())
}

/// What `mcp set` is told so that the one that is `there` is as `server`:
/// what differs, and nothing else. A key that stays is not touched where one
/// is there, and left empty where none is.
pub fn changes(server: &Server, there: &Server, keys: bool) -> J {
    let anew = server.is_address() != there.is_address();
    let runs = |of: &Server, keys: bool| given(of, keys).runs;
    let mut said = J::obj();
    if runs(server, true) != runs(there, true) && (keys || runs(server, false) != runs(there, false)) {
        match runs(server, keys) {
            Runs::Command(words) => said.set("command", J::Arr(words.iter().map(J::from).collect())),
            Runs::Address(address) => said.set("url", &address),
        }
    }
    let of = |of: &'_ Server, name: &str| of.values.iter().find(|(known, _)| server.same_value(known, name)).map(|(_, value)| value.clone());
    let mut values: Vec<(String, J)> = Vec::new();
    for (name, value) in &server.values {
        match of(there, name).filter(|_| !anew) {
            Some(theirs) if theirs == *value => {}
            Some(_) if !keys && may_be_a_key(server, name, value) => {}
            None if !keys && may_be_a_key(server, name, value) => values.push((name.clone(), J::from(""))),
            _ => values.push((name.clone(), J::from(value))),
        }
    }
    if !anew {
        values.extend(there.values.iter().filter(|(name, _)| of(server, name).is_none()).map(|(name, _)| (name.clone(), J::Null)));
    }
    if !values.is_empty() {
        said.set(server.values_are(), J::Obj(values));
    }
    let hid = |of: &Server, name: &str| of.hidden.iter().any(|known| server.same_value(known, name));
    let hide = server.hidden.iter().filter(|name| anew || !hid(there, name));
    let show = there.hidden.iter().filter(|name| !anew && !hid(server, name) && of(server, name).is_some());
    let hidden: Vec<(String, J)> = hide.map(|name| (name.clone(), J::Bool(true))).chain(show.map(|name| (name.clone(), J::Bool(false)))).collect();
    if hidden.is_empty() { said } else { said.with("hidden", J::Obj(hidden)) }
}

/// The agents that `server` is switched off for on its computer, which are
/// not given it on another either.
pub fn off(told: &told::Told, server: &told::Server) -> Vec<String> {
    let answers = |id: &str| told.agent(id).is_some_and(|agent| agent.how == told::How::Start || agent.own == Some(true));
    server.used.iter().filter(|used| used.switch() && !used.on && used.why.is_empty() && answers(&used.agent)).map(|used| used.agent.clone()).collect()
}

/// What of a server a person is told of before it goes to another computer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Along {
    /// The server's name.
    pub server: String,
    /// What may be a key, by what it is called; nothing for one that stands in
    /// its command or its address without a name.
    pub keys: Vec<String>,
    /// Whether the name of each says that it is one.
    sure: bool,
    address: bool,
    /// The program that is given by its place, and the name it goes by.
    program: Option<(String, String)>,
    /// The places of its own computer that it names: a word of its command, or
    /// the name of a variable.
    places: Vec<String>,
    /// Addresses that are each computer's own, as `localhost:3000`, and those
    /// that name its computer.
    own: Vec<String>,
    names_it: Vec<String>,
    /// Whether something goes besides the keys.
    more: bool,
}

impl Along {
    /// Of what goes of `server` to a computer that has no such one, or has it
    /// as `there`: there only of what differs. `called` are the names of the
    /// computer it is on, as `called` tells them.
    pub fn of(server: &Server, there: Option<&Server>, called: &[String]) -> Along {
        let there = there.filter(|there| there.is_address() == server.is_address());
        let runs = |of: &Server| given(of, true).runs;
        let runs = there.is_none_or(|there| runs(there) != runs(server));
        let goes = |name: &str, value: &str| !there.is_some_and(|there| there.values.iter().any(|(known, theirs)| server.same_value(known, name) && theirs == value));
        let mut along = Along { server: server.name.clone(), sure: true, address: server.is_address(), more: there.is_none_or(|there| !changes(server, there, false).members().is_empty()), ..Along::default() };
        for (name, _) in server.values.iter().filter(|(name, value)| may_be_a_key(server, name, value) && goes(name, value)) {
            along.keys.push(name.clone());
            along.sure &= shown::names_a_key(name);
        }
        let mut words: Vec<&str> = Vec::new();
        if runs {
            let keys = match &server.runs {
                Runs::Command(command) => {
                    along.program = command.first().and_then(|program| placed(program));
                    words.extend(command.iter().skip(1).map(String::as_str));
                    shown::keys_of_command(command)
                }
                Runs::Address(address) => {
                    words.push(address);
                    shown::keys_of_address(address)
                }
            };
            along.keys.extend(keys.into_iter().filter(|(_, key)| !key.is_empty()).map(|(name, _)| name));
        }
        // What is told of a word is its path or its host, never the rest.
        for word in words {
            if let Some(place) = crate::profiles::elsewhere::path_in(word) {
                along.places.push(place.to_owned());
            }
            along.leads(word, called);
        }
        for (name, value) in server.values.iter().filter(|(name, value)| !may_be_a_key(server, name, value) && goes(name, value)) {
            if crate::profiles::elsewhere::path_in(value).is_some() {
                along.places.push(name.clone());
            }
            along.leads(value, called);
        }
        for names in [&mut along.places, &mut along.own, &mut along.names_it] {
            let mut each: Vec<String> = Vec::new();
            names.retain(|name| !each.contains(name) && { each.push(name.clone()); true });
        }
        along
    }

    /// The same server on its way to another computer as well, where something
    /// else of it may differ: what there is to say of both.
    pub fn with(mut self, other: Along) -> Along {
        self.sure &= other.sure;
        self.more |= other.more;
        self.program = self.program.or(other.program);
        for (names, others) in [(&mut self.keys, other.keys), (&mut self.places, other.places), (&mut self.own, other.own), (&mut self.names_it, other.names_it)] {
            for name in others {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        self
    }

    /// Where `word` leads to its own computer, says so.
    fn leads(&mut self, word: &str, called: &[String]) {
        let Some(at) = host_of(word) else { return };
        let host = match at.rsplit_once(':') {
            Some((host, port)) if !port.is_empty() && port.bytes().all(|c| c.is_ascii_digit()) => host,
            _ => at,
        };
        let host = host.to_ascii_lowercase();
        let every = ["localhost", "0.0.0.0", "[::1]", "[::]"].contains(&host.as_str()) || host.ends_with(".localhost") || host.strip_prefix("127.").is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|c| c.is_ascii_digit() || c == b'.'));
        if every {
            self.own.push(at.to_owned());
        } else if called.contains(&host) {
            self.names_it.push(at.to_owned());
        }
    }

    /// The same for a phone, which says it in its own words: names and places,
    /// and no value.
    pub fn json(&self, revision: u32) -> String {
        let all = |names: &[String]| J::Arr(names.iter().map(J::from).collect());
        let told = J::obj().with("version", 1u64).with("name", &self.server).with("revision", u64::from(revision)).with("address", self.address);
        let mut told = told.with("sure", self.sure).with("keys", all(&self.keys)).with("places", all(&self.places)).with("own", all(&self.own)).with("leads", all(&self.names_it));
        if let Some((place, name)) = &self.program {
            told.set("program", place);
            told.set("starts", name);
        }
        told.text()
    }

    /// Whether a person has something to say to it.
    pub fn asks(&self) -> bool {
        !self.keys.is_empty() || self.program.is_some() || !self.places.is_empty() || !self.own.is_empty() || !self.names_it.is_empty()
    }

    /// Whether it is something without its keys as well.
    pub fn is_more_than_keys(&self) -> bool {
        self.more
    }

    /// Which keys it has, by their names.
    pub fn keys_say(&self) -> String {
        let (server, names) = (&self.server, named(&self.keys, self.address));
        match (self.keys.len(), self.sure) {
            (0, _) => String::new(),
            _ if self.keys.iter().all(String::is_empty) => format!("{server} has {names}."),
            (1, true) => format!("{server} has a key, {names}."),
            (1, false) => format!("{server} has what may be a key, {names}."),
            (_, false) => format!("{server} has what may be keys, {names}."),
            (count, true) => format!("{server} has {count} keys, {names}."),
        }
    }

    /// What is a place of `here`, its own computer, a sentence each: `there`
    /// are the computers it goes to.
    pub fn places_say(&self, here: &str, there: &[String]) -> Vec<String> {
        let mut said = Vec::new();
        let (to, looks, own) = (and(there), if there.len() == 1 { "looks" } else { "look" }, if there.len() == 1 { format!("{}'s own", there[0]) } else { "each one's own".to_owned() });
        if let Some((place, name)) = &self.program {
            said.push(format!("{to} {} {name} by its name: {place} is a place on {here}.", if there.len() == 1 { "starts" } else { "start" }));
        }
        if !self.places.is_empty() {
            let is = if self.places.len() == 1 { "is a place" } else { "are places" };
            let its = if there.len() == 1 { "its" } else { "their" };
            said.push(format!("{} {is} on {here}: {to} {looks} for {its} own there.", and(&self.places)));
        }
        if !self.own.is_empty() {
            let (leads, these) = if self.own.len() == 1 { ("leads", "this address is") } else { ("lead", "these addresses are") };
            said.push(format!("{} {leads} to {here} itself. On {to} {these} {own}.", and(&self.own)));
        }
        if !self.names_it.is_empty() {
            let (leads, it) = if self.names_it.len() == 1 { ("leads", "it") } else { ("lead", "them") };
            said.push(format!("{} {leads} to {here}: {to} {} {it} only in the same network.", and(&self.names_it), if there.len() == 1 { "reaches" } else { "reach" }));
        }
        said
    }
}

/// The keys of these servers by their names, and where they go: `there`, over
/// the person's own connection.
pub fn keys_say(all: &[Along], there: &[String]) -> String {
    let mut said: Vec<String> = all.iter().map(Along::keys_say).filter(|says| !says.is_empty()).collect();
    let one = all.iter().map(|along| along.keys.len()).sum::<usize>() == 1;
    let (goes, is) = if one { ("It goes", "is") } else { ("They go", "are") };
    said.push(format!("{goes} to {} over your own connection and {is} kept there as here.", and(there)));
    said.join(" ")
}

/// Names as a sentence has them, each that is none as what it is: a key in the
/// command, or in the address.
pub fn named(names: &[String], address: bool) -> String {
    let at = if address { "address" } else { "command" };
    let bare = names.iter().filter(|name| name.is_empty()).count();
    let mut all: Vec<String> = names.iter().filter(|name| !name.is_empty()).cloned().collect();
    match (bare, all.is_empty()) {
        (0, _) => {}
        (1, true) => all.push(format!("a key in its {at}")),
        (many, true) => all.push(format!("{many} keys in its {at}")),
        (1, false) => all.push(format!("one in its {at}")),
        (many, false) => all.push(format!("{many} in its {at}")),
    }
    and(&all)
}

/// The host in `word` with its port: of an address, or of an option or a
/// variable that says one alone.
fn host_of(word: &str) -> Option<&str> {
    let rest = match word.split_once("://") {
        Some((_, rest)) => rest,
        None => word.rsplit('=').next()?,
    };
    let host = rest.split(['/', '?', '#', '"', '\'', ',', ' ']).next()?;
    let host = host.rsplit('@').next()?;
    (!host.is_empty()).then_some(host)
}

/// What a server is, to tell whether two computers have the same: no value of
/// it is in here, only what this run of Moonship makes of each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Print {
    address: bool,
    /// Of what it runs, its keys left out.
    runs: u64,
    /// The keys in that, in their order, and its variables or headers, each
    /// by its name; none for what is left empty.
    keys: Vec<(String, Option<u64>)>,
    values: Vec<(String, Option<u64>)>,
}

/// How another computer's server of the same name stands to one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Beside {
    Alike,
    /// The same, but that these are empty there.
    Lacks(Vec<String>),
    /// Something else, and what: its command or address where the first is
    /// true, and these of its variables or headers.
    Different(bool, Vec<String>),
}

impl Print {
    pub fn of(server: &Server) -> Print {
        static SEED: OnceLock<RandomState> = OnceLock::new();
        let digest = |text: &str| SEED.get_or_init(RandomState::new).hash_one(text);
        let says = |text: &str| (!text.is_empty()).then(|| digest(text));
        let (runs, whole) = (given(server, false).runs, given(server, true).runs);
        let (runs, keys) = match (&runs, &whole) {
            (Runs::Command(words), Runs::Command(whole)) => (digest(&words.join("\0")), shown::keys_of_command(whole)),
            (Runs::Address(address), Runs::Address(whole)) => (digest(address), shown::keys_of_address(whole)),
            _ => (0, Vec::new()),
        };
        Print { address: server.is_address(), runs, keys: keys.into_iter().map(|(name, key)| (name, says(key))).collect(), values: server.values.iter().map(|(name, value)| (name.clone(), says(value))).collect() }
    }

    fn value(&self, name: &str) -> Option<&(String, Option<u64>)> {
        self.values.iter().find(|(known, _)| if self.address { known.eq_ignore_ascii_case(name) } else { known == name })
    }

    /// How many of its values are empty.
    pub fn empty(&self) -> usize {
        self.keys.iter().chain(&self.values).filter(|(_, says)| says.is_none()).count()
    }

    /// How `there`, the same name on another computer, stands to this one.
    pub fn beside(&self, there: &Print) -> Beside {
        let (mut lacks, mut differ) = (Vec::new(), Vec::new());
        for (name, says) in &self.values {
            match there.value(name).map(|(_, theirs)| theirs) {
                Some(theirs) if theirs == says => {}
                Some(None) => lacks.push(name.clone()),
                _ => differ.push(name.clone()),
            }
        }
        differ.extend(there.values.iter().filter(|(name, _)| self.value(name).is_none()).map(|(name, _)| name.clone()));
        // A key that was left out of a command leaves no name there, but the
        // others stand in their order.
        let mut theirs = there.keys.iter().filter(|(_, says)| says.is_some()).peekable();
        for key in self.keys.iter().filter(|(_, says)| says.is_some()) {
            if theirs.next_if_eq(&key).is_none() {
                lacks.push(key.0.clone());
            }
        }
        let runs = self.address != there.address || self.runs != there.runs || theirs.next().is_some();
        match (runs || !differ.is_empty(), lacks.is_empty()) {
            (true, _) => Beside::Different(runs, differ),
            (false, true) => Beside::Alike,
            (false, false) => Beside::Lacks(lacks),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_list::asked;

    const KEY: &str = "made-up-key-0123456789";

    fn server(json: &str) -> Server {
        let folder = std::env::temp_dir().join(format!("moonship-elsewhere-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("mcp-servers");
        asked::answer(&file, &["add", json], &asked::Here::default()).unwrap();
        let name = J::parse(json).unwrap().str("name").unwrap().to_owned();
        let read = read(&name, &mut |words| asked::answer(&file, words, &asked::Here::default())).unwrap();
        assert_eq!(super::super::read_at(&file).unwrap().of(&name).unwrap(), &read, "read whole, and hidden as it is there");
        std::fs::remove_dir_all(&folder).unwrap();
        read
    }

    #[test]
    fn a_server_is_read_whole_and_of_one_revision() {
        let linear = server(&format!(r#"{{"name":"linear","command":["npx","-y","linear-mcp"],"variables":{{"LINEAR_API_KEY":"{KEY}","REGION":"eu"}},"hidden":{{"REGION":true}}}}"#));
        assert_eq!((linear.values[0].1.as_str(), linear.hidden.as_slice()), (KEY, &["REGION".to_owned()][..]));
        // One that is changed as it is read is read anew.
        let mut asked = Vec::new();
        let read = read("linear", &mut |words| {
            asked.push(words.join(" "));
            let revision = if asked.len() < 3 { 1 } else { 2 };
            Ok(if words[0] == "entry" { format!(r#"{{"name":"linear","revision":{revision},"command":["x"],"values":[{{"name":"A_KEY","hidden":true}}]}}"#) } else { format!(r#"{{"value":"{revision}"}}"#) })
        });
        assert_eq!((read.unwrap().values[0].1.as_str(), asked.len()), ("2", 5));
    }

    #[test]
    fn what_may_be_a_key_is_named_and_left_out() {
        let there = ["studio".to_owned()];
        let linear = server(&format!(r#"{{"name":"linear","command":["npx","-y","linear-mcp"],"variables":{{"LINEAR_API_KEY":"{KEY}","REGION":"eu","GITHUB_TOKEN":"$GITHUB_TOKEN"}}}}"#));
        let along = Along::of(&linear, None, &[]);
        assert!(along.asks() && along.is_more_than_keys());
        assert_eq!(keys_say(&[along], &there), "linear has a key, LINEAR_API_KEY. It goes to studio over your own connection and is kept there as here.");
        assert_eq!(said(&linear, false).text(), r#"{"name":"linear","command":["npx","-y","linear-mcp"],"variables":{"LINEAR_API_KEY":"","REGION":"eu","GITHUB_TOKEN":"$GITHUB_TOKEN"}}"#);
        assert!(said(&linear, true).text().contains(KEY));
        // In a command, in an address, in a header, and one a person hid.
        for (json, says, without) in [
            (r#"{"name":"a","command":["serve","--api-key","KEY","--token=KEY"]}"#, "a has 2 keys, --api-key and --token.", r#"["serve","--api-key","","--token="]"#),
            (r#"{"name":"a","command":["serve","sk-KEY"]}"#, "a has a key in its command.", r#"["serve",""]"#),
            (r#"{"name":"a","command":["serve","sk-KEY","sk-2KEY"]}"#, "a has 2 keys in its command.", r#"["serve","",""]"#),
            (r#"{"name":"a","url":"https://a.example/mcp?api_key=KEY&x=1"}"#, "a has a key, api_key.", "https://a.example/mcp?api_key=&x=1"),
            (r#"{"name":"a","url":"https://a.example/v1/KEY/mcp","headers":{"Authorization":"Bearer KEY"}}"#, "a has 2 keys, Authorization and one in its address.", "https://a.example/v1//mcp"),
            (r#"{"name":"a","url":"https://a.example/mcp","headers":{"X-Region":"eu"}}"#, "a has what may be a key, X-Region.", r#""X-Region":"""#),
            (r#"{"name":"a","command":["serve"],"variables":{"WHO":"me"},"hidden":{"WHO":true}}"#, "a has what may be a key, WHO.", r#""WHO":"""#),
        ] {
            let of = server(&json.replace("KEY", KEY));
            let along = Along::of(&of, None, &[]);
            assert_eq!(along.keys_say(), says);
            let said = said(&of, false).text();
            assert!(said.contains(without) && !said.contains(KEY), "{said}");
            assert!(!format!("{along:?} {:?}", Print::of(&of)).contains(KEY));
        }
        // What says only where the key is, and what has none.
        for json in [r#"{"name":"a","url":"https://a.example/mcp","headers":{"Authorization":"Bearer ${A_KEY}"}}"#, r#"{"name":"a","command":["npx","-y","a-server","--port","80"],"variables":{"REGION":"eu"}}"#] {
            assert!(!Along::of(&server(json), None, &[]).asks(), "{json}");
        }
    }

    #[test]
    fn a_place_of_its_own_computer_is_said() {
        let there = ["studio".to_owned()];
        let of = server(r#"{"name":"notes","command":["/opt/homebrew/bin/notes","--at","~/notes","--url=http://localhost:3845/mcp"],"variables":{"CACHE":"/var/cache/notes","PEER":"http://my-mac.local:80/x"}}"#);
        let along = Along::of(&of, None, &["my-mac.local".to_owned()]);
        assert!(along.asks() && along.keys.is_empty());
        assert_eq!(
            along.places_say("this Mac", &there),
            [
                "studio starts notes by its name: /opt/homebrew/bin/notes is a place on this Mac.",
                "~/notes and CACHE are places on this Mac: studio looks for its own there.",
                "localhost:3845 leads to this Mac itself. On studio this address is studio's own.",
                "my-mac.local:80 leads to this Mac: studio reaches it only in the same network.",
            ]
        );
        assert!(said(&of, true).text().starts_with(r#"{"name":"notes","command":["notes","--at","#));
        let both = along.places_say("this Mac", &["studio".to_owned(), "pc".to_owned()]);
        assert_eq!(both[2], "localhost:3845 leads to this Mac itself. On studio and pc this address is each one's own.");
    }

    #[test]
    fn two_computers_are_compared_without_their_values() {
        let of = |command: &str, key: &str| server(&format!(r#"{{"name":"linear","command":{command},"variables":{{"LINEAR_API_KEY":"{key}","REGION":"eu"}}}}"#));
        let here = of(r#"["/opt/homebrew/bin/npx","linear-mcp"]"#, KEY);
        let beside = |there: &Server| Print::of(&here).beside(&Print::of(there));
        // The same program, wherever each computer has it.
        assert_eq!(beside(&of(r#"["npx","linear-mcp"]"#, KEY)), Beside::Alike);
        assert_eq!(beside(&of(r#"["npx","linear-mcp"]"#, "")), Beside::Lacks(vec!["LINEAR_API_KEY".into()]));
        assert_eq!(beside(&of(r#"["npx","linear-mcp"]"#, "another")), Beside::Different(false, vec!["LINEAR_API_KEY".into()]));
        assert_eq!(beside(&of(r#"["npx","other-server"]"#, KEY)), Beside::Different(true, vec![]));
        // As it stands there once it went without its key.
        for json in [r#"{"name":"a","command":["serve","sk-KEY","--token=KEY"]}"#, r#"{"name":"a","url":"https://a.example/v1/KEY/mcp","headers":{"Authorization":"KEY"}}"#] {
            let whole = server(&json.replace("KEY", KEY));
            let without = server(&said(&whole, false).text());
            let Beside::Lacks(names) = Print::of(&whole).beside(&Print::of(&without)) else { panic!("{json}") };
            assert_eq!(names.len(), 2, "{json}");
            // Beside the one that lacks it the other is another.
            assert!(matches!(Print::of(&without).beside(&Print::of(&whole)), Beside::Different(..)), "{json}");
        }
    }

    #[test]
    fn only_what_differs_is_told_to_another() {
        let here = server(&format!(r#"{{"name":"linear","command":["npx","linear-mcp"],"variables":{{"LINEAR_API_KEY":"{KEY}","REGION":"eu","NEW":"1"}}}}"#));
        let there = server(r#"{"name":"linear","command":["npx","linear-mcp"],"variables":{"LINEAR_API_KEY":"old","REGION":"eu","OLD":"1"}}"#);
        assert_eq!(changes(&here, &there, true).text(), format!(r#"{{"variables":{{"LINEAR_API_KEY":"{KEY}","NEW":"1","OLD":null}}}}"#));
        // Without its key the one that is there stays there.
        assert_eq!(changes(&here, &there, false).text(), r#"{"variables":{"NEW":"1","OLD":null}}"#);
        assert_eq!(Along::of(&here, Some(&there), &[]).keys, ["LINEAR_API_KEY"]);
        let alike = server(&format!(r#"{{"name":"linear","command":["npx","linear-mcp"],"variables":{{"LINEAR_API_KEY":"{KEY}","REGION":"us","NEW":"1"}}}}"#));
        assert!(!Along::of(&here, Some(&alike), &[]).asks(), "the key is there already");
        // Another kind has nothing of it.
        let address = server(r#"{"name":"linear","url":"https://mcp.linear.app/mcp"}"#);
        assert_eq!(changes(&here, &address, false).text(), r#"{"command":["npx","linear-mcp"],"variables":{"LINEAR_API_KEY":"","REGION":"eu","NEW":"1"}}"#);
        let only = server(r#"{"name":"linear","command":["npx","linear-mcp"],"variables":{"LINEAR_API_KEY":"old","REGION":"eu","NEW":"1"}}"#);
        assert!(!Along::of(&here, Some(&only), &[]).is_more_than_keys());
    }
}
