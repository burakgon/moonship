//! A key, a password or a token the agent needs, asked for on a card of its
//! own (`moonship secret ask`) and never in words. What the person gives goes
//! into a file each (`chat::secrets`) and nowhere else: the card keeps the
//! names, and the command that asked is told where the files are.
//!
//! A card outlives its command, as many agents end one after two minutes: it
//! stands until its time is over or the turn it was asked in is, and the same
//! names asked for again are the same card.

use super::{J, Talk, Who, js};
use crate::chat::secrets::{self, Store};
use std::time::{Duration, Instant};

/// How long a card stands where nothing else is said, and at most.
pub const STANDS: u64 = 20 * 60;
pub const LONGEST: u64 = 60 * 60;
/// The most cards at once, so that a program cannot bury a person, and what
/// one asks for at most.
const MOST: usize = 4;
const FIELDS: usize = 8;
/// The most a name of a person's says, why a key is needed, and a link.
const TITLE: usize = 80;
const WHY: usize = 600;
const LINK: usize = 2048;

/// What a client that knows no such card says in its place.
pub(super) const OLDER: &str = "Update Moonship on this device to give it here.";

/// The cards of keys, and who waits for each.
#[derive(Debug, Default)]
pub(super) struct Secrets {
    /// The Terminal whose agent asks, as its commands are named, and where
    /// its keys lie.
    pub(super) terminal: String,
    pub(super) store: Store,
    open: Vec<Card>,
    /// The cards that were answered while no command waited, until one asks
    /// for the same again.
    untold: Vec<String>,
}

#[derive(Debug)]
struct Card {
    id: String,
    /// When it is over, by the clock, in milliseconds.
    until: f64,
    /// The requests of the commands that wait, by their keys.
    waits: Vec<String>,
}

/// What became of a card, as its command is told.
fn over(how: &str) -> J {
    J::obj().with("ended", how)
}

/// What is asked for, as a card has it: the fields with their names, and
/// what it is called.
fn asked_for(request: &J) -> Result<(String, Vec<J>), String> {
    let line = |words: &str| words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut fields: Vec<J> = Vec::new();
    for field in request.arr("fields") {
        let name = line(field.str("name").unwrap_or_default());
        if name.is_empty() || name.chars().count() > TITLE {
            return Err(format!("Say in up to {TITLE} letters what the person is to give, as “npm token”."));
        }
        let id = match field.str("id").filter(|id| !id.is_empty()) {
            Some(id) if secrets::valid_name(id) => id.to_owned(),
            Some(_) => return Err(format!("A name is up to {} letters, digits and underscores, and begins with a letter.", secrets::NAME_MAX)),
            None => secrets::name_of(&name).ok_or_else(|| format!("Give “{name}” a name of letters and digits too, as NPM_TOKEN."))?,
        };
        if fields.iter().any(|field| field.str("id") == Some(&id)) {
            return Err(format!("{id} is asked for twice."));
        }
        let mut told = J::obj().with("id", id).with("name", name);
        for flag in ["secret", "needed"] {
            if field.get(flag).is_none_or(|set| *set == J::Bool(true)) {
                told.set(flag, true);
            }
        }
        fields.push(told);
    }
    if fields.is_empty() || fields.len() > FIELDS {
        return Err(format!("One card asks for one to {FIELDS} keys."));
    }
    let names: Vec<&str> = fields.iter().filter_map(|field| field.str("name")).collect();
    let title = match names.as_slice() {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        names => names.concat(),
    };
    Ok((title, fields))
}

/// A link that opens in a browser, as it was given.
fn link(url: &str) -> Result<&str, String> {
    let url = url.trim();
    let web = ["https://", "http://"].iter().any(|scheme| url.strip_prefix(scheme).is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/')));
    if web && url.len() <= LINK && !url.chars().any(|c| c.is_whitespace() || c.is_control()) { Ok(url) } else { Err("The link is one that opens in a browser, as https://www.npmjs.com/settings.".into()) }
}

fn ids(card: &J) -> Vec<&str> {
    let mut ids: Vec<&str> = card.arr("fields").iter().filter_map(|field| field.str("id")).collect();
    ids.sort_unstable();
    ids
}

/// Whether an ask is a card of keys.
pub(super) fn is(item: &J) -> bool {
    item.str("of") == Some("secret")
}

impl Talk {
    /// The Terminal whose agent this conversation is with: what is asked for
    /// there is asked for here, and kept by it.
    pub fn of_terminal(&mut self, terminal: &str) {
        self.keeps(terminal, Store::of(terminal));
    }

    pub(super) fn keeps(&mut self, terminal: &str, store: Store) {
        self.secrets.terminal = format!("Terminal {terminal}");
        self.secrets.store = store;
    }

    /// A program asks for a key, by the request `key`: answered later, once
    /// the person has given it or the card is over, or why nobody is asked.
    pub(super) fn ask_secret(&mut self, who: &Who, key: &str, request: &J) -> Option<Result<J, String>> {
        if !who.inside {
            return Some(Err("An agent asks for a key from its own Terminal.".into()));
        }
        // One of another Terminal would have what is given to this one's.
        if who.by != self.secrets.terminal {
            return Some(Err("A key is asked for in the chat of one’s own Terminal.".into()));
        }
        let (title, fields) = match asked_for(request) {
            Ok(asked) => asked,
            Err(why) => return Some(Err(why)),
        };
        let why = request.str("why").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        if why.chars().count() > WHY {
            return Some(Err(format!("Say in up to {WHY} letters what it is for.")));
        }
        let url = match request.str("url").filter(|url| !url.is_empty()).map(link).transpose() {
            Ok(url) => url,
            Err(why) => return Some(Err(why)),
        };
        let stands = request.num("stands").map_or(STANDS, |seconds| seconds.clamp(1.0, LONGEST as f64) as u64);
        let until = js::now_ms() + stands as f64 * 1000.0;
        let mut ask = J::obj().with("kind", "ask").with("of", "secret").with("title", title).with("what", OLDER).with("fields", J::Arr(fields)).with("until", until).with("state", "open");
        // The same card, for one that comes again.
        let same = |talk: &Self, id: &str| talk.item(id).filter(|card| ids(card) == ids(&ask));
        if let Some(at) = self.secrets.untold.iter().position(|id| same(self, id).is_some()) {
            let id = self.secrets.untold.remove(at);
            return Some(Ok(self.item(&id).map_or_else(|| over("over"), |card| self.given(&card))));
        }
        if let Some(at) = self.secrets.open.iter().position(|card| same(self, &card.id).is_some_and(|item| item.str("state") == Some("open"))) {
            let card = &mut self.secrets.open[at];
            card.until = card.until.max(until);
            if !card.waits.iter().any(|waits| waits == key) {
                card.waits.push(key.to_owned());
            }
            let (id, until) = (card.id.clone(), card.until);
            if let Some(item) = self.item(&id).filter(|item| item.num("until").is_some_and(|told| told < until)) {
                self.put(item.with("until", until));
            }
            return None;
        }
        // A person who said no in this turn is not asked the same again.
        let no = |item: &J| is(item) && item.get("answer").is_some_and(|answer| answer.str("choice") == Some("decline")) && ids(item) == ids(&ask);
        let turn = self.running.clone();
        if turn.is_some() && self.entries.iter().rev().take_while(|entry| entry.id != *turn.as_ref().unwrap()).any(|entry| entry.kind == "ask" && entry.item.as_ref().is_some_and(no)) {
            return Some(Ok(over("declined")));
        }
        if self.secrets.open.len() >= MOST {
            return Some(Err(format!("{MOST} cards wait for the person already. Ask again once one is answered.")));
        }
        let id = self.new_id();
        ask.set("id", id.as_str());
        if !why.is_empty() {
            ask.set("why", why);
        }
        if let Some(url) = url {
            ask.set("url", url);
        }
        if let Some(turn) = turn {
            ask.set("turn", turn);
        }
        self.secrets.open.push(Card { id, until, waits: vec![key.to_owned()] });
        self.put(ask);
        None
    }

    /// What gave a key, for its place among the files: an item of this very
    /// conversation, as its Terminal may hold others after it.
    pub(super) fn giver(&self, id: &str) -> String {
        format!("{} {id}", self.chat)
    }

    /// What the command is told of a card that was answered: where each key
    /// lies, or that the person said no.
    fn given(&self, card: &J) -> J {
        let answer = card.get("answer").cloned().unwrap_or_default();
        if answer.str("choice") == Some("decline") {
            return over("declined");
        }
        let id = card.str("id").unwrap_or_default();
        let mut saved = J::obj();
        for name in answer.arr("secret").iter().filter_map(J::as_str) {
            // One that went meanwhile, after a day, is none that was given.
            if self.secrets.store.has(&self.giver(id), name)
                && let Some(path) = self.secrets.store.path(&self.giver(id), name)
            {
                saved.set(name, path.to_string_lossy().into_owned());
            }
        }
        J::obj().with("saved", saved)
    }

    /// The person's answer to a card of keys: what they gave goes into its
    /// files, and its names alone into the conversation.
    pub(super) fn answer_secret(&mut self, by: &str, key: &str, mut ask: J, request: &J) -> Result<J, String> {
        let id = ask.str("id").unwrap_or_default().to_owned();
        let mut answer = J::obj().with("by", by);
        if request.str("choice") == Some("decline") {
            answer.set("choice", "decline");
        } else {
            let given = request.get("secret").filter(|given| matches!(given, J::Obj(_))).ok_or("Give it, or decline.")?;
            let fields = ask.arr("fields");
            let several = fields.len() > 1;
            let mut all = Vec::new();
            for (id, typed) in given.members() {
                let field = fields.iter().find(|field| field.str("id") == Some(id)).ok_or("That is not asked for.")?;
                let typed = typed.as_str().unwrap_or_default();
                if typed.trim().is_empty() {
                    continue;
                }
                let value = secrets::value(typed).map_err(|why| if several { format!("{}: {why}", field.str("name").unwrap_or(id)) } else { why.to_owned() })?;
                all.push((id.to_owned(), value.to_owned()));
            }
            if let Some(field) = fields.iter().find(|field| field.flag("needed") && !all.iter().any(|(id, _)| field.str("id") == Some(id))) {
                return Err(format!("Give {} too, or decline.", field.str("name").unwrap_or_default()));
            }
            if all.is_empty() {
                return Err("Give it, or decline.".into());
            }
            self.secrets.store.keep(&self.giver(&id), &all)?;
            answer.set("secret", J::Arr(all.into_iter().map(|(id, _)| J::Str(id)).collect()));
        }
        answer.set("key", key);
        ask.set("state", "answered");
        ask.set("answer", answer);
        self.put(ask.clone());
        let waits = self.secrets.open.iter().position(|card| card.id == id).map(|at| self.secrets.open.remove(at).waits).unwrap_or_default();
        if waits.is_empty() {
            self.secrets.untold.push(id);
        }
        let told = self.given(&ask);
        self.tell_askers(waits, &told);
        Ok(J::obj())
    }

    fn tell_askers(&mut self, waits: Vec<String>, told: &J) {
        for key in waits {
            self.later.tell(&key, Ok(told.clone()));
        }
    }

    /// The commands whose requests had these keys are gone.
    pub fn askers_left(&mut self, keys: &[String]) {
        for card in &mut self.secrets.open {
            card.waits.retain(|waits| !keys.contains(waits));
        }
        self.pages_left(keys);
        self.takers_left(keys);
    }

    /// Closes each card that is over: withdrawn with its turn, its time
    /// passed, or nobody there who would hear of it. Whoever waits is told.
    pub(super) fn secrets_due(&mut self) {
        if self.secrets.open.is_empty() {
            return;
        }
        let now = js::now_ms();
        for card in std::mem::take(&mut self.secrets.open) {
            let item = self.item(&card.id).filter(|item| item.str("state") == Some("open"));
            let left = card.waits.is_empty() && self.running.is_none();
            let how = match &item {
                None => "over",
                Some(_) if now >= card.until => "time",
                Some(_) if left => "over",
                Some(_) => {
                    self.secrets.open.push(card);
                    continue;
                }
            };
            if let Some(item) = item {
                self.put(item.with("state", "gone"));
            }
            self.tell_askers(card.waits, &over(how));
        }
    }

    /// Another conversation begins in its place: what was given in this one
    /// goes with it, and what it still asked for is asked no more.
    pub(super) fn secrets_end(&mut self) {
        for card in std::mem::take(&mut self.secrets.open) {
            if let Some(item) = self.item(&card.id).filter(|item| item.str("state") == Some("open")) {
                self.put(item.with("state", "gone"));
            }
            self.tell_askers(card.waits, &over("over"));
        }
        self.secrets.untold.clear();
        self.secrets.store.end();
    }

    /// When the first of them is over.
    pub(super) fn secrets_wake(&self) -> Option<Instant> {
        let until = self.secrets.open.iter().map(|card| card.until).fold(f64::INFINITY, f64::min);
        until.is_finite().then(|| Instant::now() + Duration::from_millis((until - js::now_ms()).clamp(0.0, 1000.0 * LONGEST as f64) as u64 + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, Tried, person, request, talk};
    use super::*;
    use crate::chat::drive::Event;
    use std::path::PathBuf;

    const KEY: &str = "npm_Qx7TzLm20PaWcVb8RkYe41HsNdUfGiJo35Mn";
    const ASKS: &str = r#""do":"secret","fields":[{"name":"npm token"}],"why":"to publish orbit","url":"https://www.npmjs.com/settings/tokens""#;

    /// A conversation in Terminal 7, whose keys lie in a folder of the
    /// test's own.
    struct Asked {
        talk: Tried,
        driver: Taker,
        folder: PathBuf,
        requests: usize,
    }

    impl Drop for Asked {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    fn agent() -> Who {
        Who { inside: true, by: "Terminal 7".into() }
    }

    impl Asked {
        fn new(name: &str) -> Asked {
            let folder = std::env::temp_dir().join(format!("ms-talk-secret-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let mut talk = talk(&format!("secret-{name}"));
            talk.keeps("7", Store::at(folder.join("secrets").join("7")));
            let mut driver = Taker::default();
            driver.turns = true;
            Asked { talk, driver, folder, requests: 0 }
        }

        /// The answer to a request of `who`; "" where it comes later.
        fn says(&mut self, who: &Who, members: &str) -> String {
            self.requests += 1;
            self.again(who, &format!("r{}", self.requests), members)
        }

        fn again(&mut self, who: &Who, key: &str, members: &str) -> String {
            self.talk.request(who, &request(&format!(r#"{{"key":"{key}",{members}}}"#)), &mut self.driver)
        }

        /// A command of the agent asks: its key.
        fn asks(&mut self, members: &str) -> String {
            assert_eq!(self.says(&agent(), members), "", "answered later");
            format!("r{}", self.requests)
        }

        fn card(&self) -> J {
            self.talk.recent(9).into_iter().rfind(is).unwrap()
        }

        fn gives(&mut self, who: &Who, given: &str) -> String {
            let id = self.card().str("id").unwrap().to_owned();
            self.says(who, &format!(r#""do":"answer","ask":"{id}",{given}"#))
        }

        /// What the commands were told since, each by its key.
        fn told(&mut self) -> Vec<(String, String)> {
            self.talk.take_later()
        }

        fn begins(&mut self) {
            self.says(&person(), r#""do":"send","text":"Publish it""#);
        }

        fn read(&self, name: &str) -> Vec<(String, String)> {
            let mut found = Vec::new();
            let mut folders = vec![self.folder.join("secrets")];
            while let Some(folder) = folders.pop() {
                for path in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
                    if path.is_dir() {
                        folders.push(path);
                    } else if path.file_name().unwrap() == name {
                        found.push((path.display().to_string(), std::fs::read_to_string(&path).unwrap()));
                    }
                }
            }
            found
        }
    }

    #[test]
    fn a_key_goes_from_its_card_into_its_file_and_stands_nowhere_else() {
        let mut t = Asked::new("given");
        t.begins();
        let key = t.asks(ASKS);
        let card = t.card();
        let said = |name: &str| card.str(name).unwrap_or_default().to_owned();
        assert_eq!([said("kind"), said("of"), said("title"), said("why"), said("url"), said("state")], ["ask", "secret", "npm token", "to publish orbit", "https://www.npmjs.com/settings/tokens", "open"]);
        assert_eq!(card.get("fields").unwrap().text(), r#"[{"id":"NPM_TOKEN","name":"npm token","secret":true,"needed":true}]"#);
        assert!(card.num("until").unwrap() > js::now_ms() + 19.0 * 60_000.0 && card.str("turn").is_some());
        let state = t.talk.state();
        assert_eq!((state.str("phase"), state.arr("asks").len()), (Some("asking"), 1));
        assert!(t.told().is_empty());

        let answered = t.gives(&person(), &format!(r#""secret":{{"NPM_TOKEN":"  {KEY}\n"}}"#));
        assert!(answered.contains(r#""ok":true"#), "{answered}");
        let files = t.read("NPM_TOKEN");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].1, KEY);
        // The command is told where it lies, once.
        let told = t.told();
        assert_eq!(told, [(key.clone(), format!(r#"{{"re":"{key}","ok":true,"saved":{{"NPM_TOKEN":"{}"}}}}"#, files[0].0))]);
        assert!(t.told().is_empty());
        assert_eq!(t.card().get("answer").unwrap().text(), r#"{"by":"Ada's iPhone","secret":["NPM_TOKEN"],"key":"r3"}"#);
        assert_eq!((t.talk.state().str("phase"), t.driver.sent.len()), (Some("working"), 1));

        // Nothing that is told, kept or asked for has it.
        t.talk.publish_state();
        let mut all = vec![answered, t.card().text(), t.talk.state().text(), t.talk.take_out().concat(), told[0].1.clone()];
        all.extend(t.talk.take_shown().iter().map(J::text));
        all.extend(t.talk.hello(None, 40, true, false));
        all.push(t.says(&person(), &format!(r#""do":"find","text":"{}""#, &KEY[..12])));
        all.push(t.says(&agent(), r#""do":"page","before":"zzz""#));
        all.push(std::fs::read_to_string(std::env::temp_dir().join(format!("ms-talk-{}-secret-given", std::process::id())).join("c.jsonl")).unwrap());
        for text in all {
            assert!(!text.contains(&KEY[4..12]), "{text}");
        }
    }

    #[test]
    fn the_first_of_two_devices_counts_and_the_same_answer_again_is_no_other() {
        let mut t = Asked::new("two");
        let key = t.asks(ASKS);
        let id = t.card().str("id").unwrap().to_owned();
        let mac = Who { inside: false, by: "Ada's Mac".into() };
        let give = |value: &str| format!(r#""do":"answer","ask":"{id}","secret":{{"NPM_TOKEN":"{value}"}}"#);
        assert!(t.again(&mac, "m1", &give(KEY)).contains(r#""ok":true"#));
        let second = t.says(&person(), &give("another"));
        assert!(second.contains("Ada's Mac answered it already.") && !second.contains("another"), "{second}");
        assert!(t.says(&person(), &format!(r#""do":"answer","ask":"{id}","choice":"decline""#)).contains("answered it already"));
        // Its line was lost on the way: it is the same answer.
        t.talk.keys.clear();
        assert!(t.again(&mac, "m1", &give(KEY)).contains(r#""ok":true"#));
        let files = t.read("NPM_TOKEN");
        assert_eq!((files.len(), files[0].1.as_str()), (1, KEY));
        assert_eq!(t.told().iter().map(|(told, _)| told == &key).collect::<Vec<_>>(), [true]);
    }

    #[test]
    fn a_program_asks_in_its_own_chat_alone_and_never_answers() {
        let mut t = Asked::new("whose");
        let of = |inside, by: &str| Who { inside, by: by.into() };
        assert!(t.says(&person(), ASKS).contains("An agent asks for a key from its own Terminal."));
        for by in ["Terminal 8", "A program in a Terminal", "", "Terminal 71"] {
            assert!(t.says(&of(true, by), ASKS).contains("in the chat of one’s own Terminal"), "{by}");
        }
        assert!(t.talk.recent(9).is_empty());
        t.asks(ASKS);
        // What asked cannot give itself one, nor say no for the person.
        for given in [r#""secret":{"NPM_TOKEN":"mine"}"#, r#""choice":"decline""#] {
            assert!(t.gives(&agent(), given).contains("The rest is the person's"));
        }
        assert_eq!(t.card().str("state"), Some("open"));
        assert!(t.read("NPM_TOKEN").is_empty() && t.told().is_empty());
        // A conversation whose Terminal is not known takes none.
        let mut none = talk("secret-nowhere");
        assert!(none.request(&agent(), &request(&format!(r#"{{"key":"k",{ASKS}}}"#)), &mut Taker::default()).contains("error"));
    }

    #[test]
    fn several_are_given_on_one_card_and_what_is_wrong_with_one_is_said_without_it() {
        let mut t = Asked::new("several");
        let key = t.asks(r#""do":"secret","fields":[{"id":"PG_USER","name":"database user","secret":false},{"name":"database password"},{"name":"certificate","needed":false}]"#);
        let card = t.card();
        assert_eq!(card.str("title"), Some("database user, database password and certificate"));
        assert_eq!(
            card.get("fields").unwrap().text(),
            r#"[{"id":"PG_USER","name":"database user","needed":true},{"id":"DATABASE_PASSWORD","name":"database password","secret":true,"needed":true},{"id":"CERTIFICATE","name":"certificate","secret":true}]"#
        );
        for (given, says) in [
            (r#""secret":{"PG_USER":"ada"}"#, "Give database password too, or decline."),
            (r#""secret":{"PG_USER":"ada","DATABASE_PASSWORD":"  "}"#, "Give database password too, or decline."),
            (r#""secret":{"PG_USER":"ada","DATABASE_PASSWORD":"hush1\nhush2"}"#, "database password: It has more than one line"),
            (r#""secret":{"PG_USER":"ada","DATABASE_PASSWORD":"hush","OTHER":"hush3"}"#, "That is not asked for."),
            (r#""secret":{}"#, "Give database user too, or decline."),
            (r#""secret":"hush""#, "Give it, or decline."),
            (r#""choice":"allow""#, "Give it, or decline."),
        ] {
            let answer = t.gives(&person(), given);
            assert!(answer.contains(says) && !answer.contains("hush"), "{given}: {answer}");
            assert!(t.card().str("state") == Some("open") && t.read("PG_USER").is_empty(), "{given}");
        }
        assert!(t.gives(&person(), r#""secret":{"PG_USER":"ada","DATABASE_PASSWORD":"hush hush","CERTIFICATE":""}"#).contains(r#""ok":true"#));
        assert_eq!(t.card().get("answer").unwrap().arr("secret").len(), 2);
        assert_eq!(t.read("DATABASE_PASSWORD")[0].1, "hush hush");
        let told = J::parse(&t.told()[0].1).unwrap();
        assert_eq!((told.str("re"), told.get("saved").unwrap().members().len()), (Some(key.as_str()), 2));
    }

    #[test]
    fn a_card_outlives_the_command_that_asked_and_the_same_names_are_the_same_card() {
        let mut t = Asked::new("outlives");
        t.begins();
        let first = t.asks(&format!(r#"{ASKS},"stands":600"#));
        let until = t.card().num("until").unwrap();
        // The agent's shell ended it. It asks once more, for longer.
        t.talk.askers_left(std::slice::from_ref(&first));
        t.talk.publish_state();
        assert_eq!(t.card().str("state"), Some("open"));
        let second = t.asks(ASKS);
        assert_eq!(t.talk.state().arr("asks").len(), 1);
        assert!(t.card().num("until").unwrap() > until + 9.0 * 60_000.0);
        // One that waits for a shorter time takes none of it away.
        let third = t.asks(&format!(r#"{ASKS},"stands":1"#));
        t.talk.publish_state();
        assert_eq!(t.card().str("state"), Some("open"));
        // Answered while nobody waited: the next that asks has it at once.
        t.talk.askers_left(&[second, third]);
        t.gives(&person(), &format!(r#""secret":{{"NPM_TOKEN":"{KEY}"}}"#));
        assert!(t.told().is_empty());
        let told = t.says(&agent(), ASKS);
        assert!(told.contains(&t.read("NPM_TOKEN")[0].0), "{told}");
        // It is asked anew after that: the first may have been the wrong one.
        t.asks(ASKS);
        assert_eq!(t.card().str("state"), Some("open"));
        t.gives(&person(), r#""secret":{"NPM_TOKEN":"another"}"#);
        let mut values: Vec<String> = t.read("NPM_TOKEN").into_iter().map(|(_, value)| value).collect();
        values.sort();
        assert_eq!(values, ["another", KEY]);
    }

    #[test]
    fn a_person_who_said_no_is_not_asked_the_same_again_in_that_turn() {
        let mut t = Asked::new("declined");
        t.begins();
        let key = t.asks(ASKS);
        assert!(t.gives(&person(), r#""choice":"decline""#).contains(r#""ok":true"#));
        assert_eq!(t.told(), [(key.clone(), format!(r#"{{"re":"{key}","ok":true,"ended":"declined"}}"#))]);
        assert_eq!(t.card().get("answer").unwrap().str("choice"), Some("decline"));
        assert!(t.says(&agent(), ASKS).contains(r#""ended":"declined""#));
        assert!(t.talk.state().arr("asks").is_empty() && t.read("NPM_TOKEN").is_empty());
        // Another key is another question, and so is this one in another turn.
        t.asks(r#""do":"secret","fields":[{"name":"GitHub token"}]"#);
        t.talk.apply(Event::Ended("stopped"), &mut t.driver);
        t.talk.publish_state();
        t.told();
        t.begins();
        t.asks(ASKS);
        assert_eq!(t.card().str("state"), Some("open"));
    }

    #[test]
    fn a_card_is_over_with_its_time_its_turn_or_nobody_who_waits() {
        let mut t = Asked::new("over");
        let ended = |t: &mut Asked| {
            t.talk.publish_state();
            let told: Vec<J> = t.told().iter().map(|(_, line)| J::parse(line).unwrap()).collect();
            (t.card().str("state").unwrap().to_owned(), told.iter().map(|told| told.str("ended").unwrap_or_default().to_owned()).collect::<Vec<_>>())
        };
        // Its time.
        t.begins();
        t.asks(&format!(r#"{ASKS},"stands":1"#));
        assert_eq!(ended(&mut t), ("open".into(), vec![]));
        // The chat's own clock wakes it as that is over, and no later.
        assert!(t.talk.wake().is_some_and(|at| at.saturating_duration_since(Instant::now()) <= Duration::from_millis(1100)));
        t.talk.secrets.open[0].until = js::now_ms() - 1.0;
        assert_eq!(ended(&mut t), ("gone".into(), vec!["time".into()]));
        assert!(t.gives(&person(), &format!(r#""secret":{{"NPM_TOKEN":"{KEY}"}}"#)).contains("It was withdrawn."));
        assert!(t.read("NPM_TOKEN").is_empty());
        // The turn was stopped.
        t.asks(ASKS);
        t.talk.apply(Event::Ended("stopped"), &mut t.driver);
        assert_eq!(ended(&mut t), ("gone".into(), vec!["over".into()]));
        // A command in the background goes on waiting past its turn.
        t.begins();
        let key = t.asks(ASKS);
        t.talk.apply(Event::Ended("done"), &mut t.driver);
        assert_eq!(ended(&mut t), ("open".into(), vec![]));
        assert_eq!(t.talk.state().str("phase"), Some("asking"));
        // With nobody left who waits, nobody would hear of it.
        t.talk.askers_left(&[key]);
        assert_eq!(ended(&mut t), ("gone".into(), vec![]));
        assert_eq!((t.talk.state().str("phase"), t.talk.secrets.open.len()), (Some("quiet"), 0));
    }

    #[test]
    fn what_was_given_goes_with_the_conversation_as_another_begins_in_its_place() {
        let mut t = Asked::new("anew");
        t.asks(ASKS);
        t.gives(&person(), &format!(r#""secret":{{"NPM_TOKEN":"{KEY}"}}"#));
        t.told();
        let waits = t.asks(r#""do":"secret","fields":[{"name":"GitHub token"}]"#);
        // Told once more of a line that stands already, nothing goes.
        let line = |id: &str| Event::Set(request(&format!(r#"{{"id":"{id}","kind":"note","of":"new","tone":"plain","text":"Another conversation begins."}}"#)));
        t.talk.apply(line("n1"), &mut t.driver);
        assert_eq!((t.read("NPM_TOKEN").len(), t.card().str("state")), (0, Some("gone")));
        assert_eq!(t.told(), [(waits.clone(), format!(r#"{{"re":"{waits}","ok":true,"ended":"over"}}"#))]);
        t.asks(ASKS);
        t.gives(&person(), &format!(r#""secret":{{"NPM_TOKEN":"{KEY}"}}"#));
        t.talk.apply(line("n1"), &mut t.driver);
        assert_eq!(t.read("NPM_TOKEN").len(), 1);
        // As in the agent's own Terminal, where its program tells of it.
        t.talk.another_began("0b1f2c3d-0000-4000-8000-000000000001", false);
        assert!(t.read("NPM_TOKEN").is_empty());
    }

    #[test]
    fn what_asks_is_bounded_and_a_permission_goes_before_it() {
        let mut t = Asked::new("bounds");
        for (asks, says) in [
            (r#""fields":[]"#, "One card asks for one to 8 keys."),
            (r#""fields":[{"name":" "}]"#, "Say in up to 80 letters what the person is to give"),
            (r#""fields":[{"name":"npm token","id":"npm-token"}]"#, "A name is up to 64 letters"),
            (r#""fields":[{"name":"密码"}]"#, "Give “密码” a name of letters and digits too"),
            (r#""fields":[{"name":"npm token"},{"name":"NPM_TOKEN"}]"#, "NPM_TOKEN is asked for twice."),
            (r#""fields":[{"name":"npm token"}],"url":"file:///etc/passwd""#, "The link is one that opens in a browser"),
            (r#""fields":[{"name":"npm token"}],"url":"https://a b""#, "The link is one that opens in a browser"),
        ] {
            assert!(t.says(&agent(), &format!(r#""do":"secret",{asks}"#)).contains(says), "{asks}");
        }
        let many: Vec<String> = (0..9).map(|n| format!(r#"{{"name":"key {n}"}}"#)).collect();
        assert!(t.says(&agent(), &format!(r#""do":"secret","fields":[{}]"#, many.join(","))).contains("one to 8 keys"));
        assert!(t.says(&agent(), &format!(r#"{},"why":"{}""#, r#""do":"secret","fields":[{"name":"npm token"}]"#, "w".repeat(601))).contains("Say in up to 600 letters"));
        assert!(t.talk.recent(9).is_empty());
        for n in 0..MOST {
            t.asks(&format!(r#""do":"secret","fields":[{{"name":"key {n}"}}]"#));
        }
        assert!(t.says(&agent(), ASKS).contains("4 cards wait for the person already."));
        // What keeps the agent itself comes first, whenever it came.
        t.talk.apply(Event::Set(request(r#"{"id":"p1","kind":"ask","of":"command","title":"Run this command?","state":"open","choices":[{"id":"allow","name":"Allow Once"}]}"#)), &mut t.driver);
        let asks = t.talk.state();
        assert_eq!((asks.arr("asks").len(), asks.arr("asks")[0].as_str()), (MOST + 1, Some("p1")));
    }
}
