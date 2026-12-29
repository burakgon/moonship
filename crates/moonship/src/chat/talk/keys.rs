//! Keys that go with a message and stand nowhere in it (0.53): its words have
//! a place for each, `⟦NPM_TOKEN⟧`, the key lies in a file only this account
//! reads ([`Store`](crate::chat::secrets::Store)), and the agent is given
//! where. What it is told so comes back in its own record, and is a place
//! again there.

use super::{J, Talk};
use crate::chat::secrets::{self, valid_name};

/// The names of the keys that go with a message, on its item and in a draft.
pub(super) const SECRETS: &str = "secrets";
/// How many go with one.
const MOST: usize = 8;
/// What the agent reads of one, around where it lies.
const SAVED: &str = " (saved in `";
const NEVER: &str = "`; read it inside commands and never print it)";

/// What an agent is told of the key `name` that lies at `path`.
pub fn lies(name: &str, path: &std::path::Path) -> String {
    format!("{name}{SAVED}{}{NEVER}", path.display())
}

fn place(name: &str) -> String {
    format!("⟦{name}⟧")
}

/// The names that have a place in `text`, each once.
fn places(text: &str) -> Vec<&str> {
    let mut names = Vec::new();
    for part in text.split('⟦').skip(1) {
        if let Some((name, _)) = part.split_once('⟧')
            && valid_name(name)
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

/// `text` as it stands in the conversation, where its agent's record has it
/// as the agent was given it: the names of the keys in it, and the words.
fn unsaid(text: &str) -> Option<(String, Vec<String>)> {
    let (mut out, mut rest, mut names) = (String::new(), text, Vec::<String>::new());
    while let Some(at) = rest.find(SAVED) {
        let after = &rest[at + SAVED.len()..];
        let name = rest[..at].rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next().unwrap_or_default();
        let end = after.find(NEVER).filter(|end| valid_name(name) && after.starts_with('/') && !after[..*end].contains(['`', '\n']));
        let Some(end) = end else {
            out.push_str(&rest[..at + SAVED.len()]);
            rest = after;
            continue;
        };
        out.push_str(&rest[..at - name.len()]);
        out.push_str(&place(name));
        if !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
        rest = &after[end + NEVER.len()..];
    }
    out.push_str(rest);
    (!names.is_empty()).then_some((out, names))
}

fn named(item: &J) -> Vec<String> {
    item.arr(SECRETS).iter().filter_map(J::as_str).map(str::to_owned).collect()
}

fn set_names(item: &mut J, names: Vec<String>) {
    if names.is_empty() {
        item.remove(SECRETS);
    } else {
        item.set(SECRETS, J::Arr(names.into_iter().map(J::Str).collect()));
    }
}

/// A draft's keys, as another device is told them: the name of each and its
/// last four letters, and never more.
pub(super) fn of_draft(request: &J) -> Vec<J> {
    let one = |key: &J| {
        let name = key.str("name").filter(|name| valid_name(name))?;
        let tail: String = key.str("tail").unwrap_or_default().chars().take(4).collect();
        Some(J::obj().with("name", name).with("tail", tail))
    };
    request.arr(SECRETS).iter().filter_map(one).take(MOST).collect()
}

impl Talk {
    /// Whether keys can go with a message: they have a place to lie in.
    pub(super) fn keeps_keys(&self) -> bool {
        !self.helper && self.secrets.store.path("message", "KEY").is_some()
    }

    /// Notes on message `item` the keys that `request` gives with it, and
    /// keeps them. One that is named in its words and was not given is the one
    /// that an earlier message of the conversation had, as where that is sent
    /// again; a place nobody gave a key for is words like any other.
    pub(super) fn takes_keys(&mut self, inside: bool, item: &mut J, request: &J) -> Result<(), String> {
        let id = item.str("id").unwrap_or_default().to_owned();
        let mut text = item.str("text").unwrap_or_default().to_owned();
        // The first words of a start have a place of their own for each.
        let begun = if self.keeps_keys() { secrets::start::taken(&text)? } else { None };
        let mut all: Vec<(String, String)> = Vec::new();
        if let Some((words, keys)) = begun {
            item.set("text", words.as_str());
            (text, all) = (words, keys);
        }
        let placed = places(&text);
        let told = request.arr(SECRETS);
        if told.is_empty() && placed.is_empty() {
            set_names(item, Vec::new());
            return Ok(());
        }
        if !told.is_empty() && (inside || !self.keeps_keys()) {
            return Err(if inside { "Only a person gives a key with a message." } else { "This chat can keep no key." }.into());
        }
        if told.len() > MOST {
            return Err(format!("A message takes up to {MOST} keys."));
        }
        for key in told {
            let name = key.str("name").filter(|name| valid_name(name)).ok_or("A key’s name is letters, digits and underscores.")?;
            if all.iter().any(|(known, _)| known == name) {
                return Err(format!("This message has two keys called {name}."));
            }
            if !placed.contains(&name) {
                continue;
            }
            let Some(value) = key.str("value") else { continue };
            all.push((name.to_owned(), secrets::value(value).map_err(|why| format!("{name}: {why}"))?.to_owned()));
        }
        for name in &placed {
            if all.iter().any(|(known, _)| known == name) || self.has_key(&id, name) {
                continue;
            }
            match self.key_of_before(name) {
                Some(value) => all.push(((*name).to_owned(), value)),
                None if told.iter().any(|key| key.str("name") == Some(name)) || self.was_key(name) => return Err(format!("{name} is no longer kept. Paste it again.")),
                None => {}
            }
        }
        if !all.is_empty() {
            self.secrets.store.keep(&self.giver(&id), &all)?;
        }
        set_names(item, placed.into_iter().filter(|name| self.has_key(&id, name)).map(str::to_owned).collect());
        Ok(())
    }

    fn has_key(&self, id: &str, name: &str) -> bool {
        self.secrets.store.has(&self.giver(id), name)
    }

    /// The messages that had a key called `name`, the newest first.
    fn had_key<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        let had = move |id: &&str| self.item(id).is_some_and(|item| item.arr(SECRETS).iter().any(|known| known.as_str() == Some(name)));
        self.entries.iter().rev().filter(|entry| entry.kind == "user").map(|entry| entry.id.as_str()).filter(had)
    }

    fn was_key(&self, name: &str) -> bool {
        self.had_key(name).next().is_some()
    }

    fn key_of_before(&self, name: &str) -> Option<String> {
        let id = self.had_key(name).find(|id| self.has_key(id, name))?;
        std::fs::read_to_string(self.secrets.store.path(&self.giver(id), name)?).ok()
    }

    /// The words of `item` as its agent is given them: in the place of each
    /// key where it lies. An error where one is there no more.
    pub(super) fn says_where(&self, item: &J, text: String) -> Result<String, String> {
        let id = item.str("id").unwrap_or_default();
        named(item).into_iter().try_fold(text, |text, name| {
            let path = self.secrets.store.path(&self.giver(id), &name).filter(|_| self.has_key(id, &name));
            let path = path.ok_or_else(|| format!("{name} is no longer kept. Paste it again."))?;
            Ok(text.replace(&place(&name), &lies(&name, &path)))
        })
    }

    /// Message `other` goes with `first` from here on, as its `text`: with its
    /// keys. One of the same name has another then.
    pub(super) fn joins_keys(&self, first: &mut J, other: &J, mut text: String) -> String {
        let mut names = named(first);
        let (to, from) = (self.giver(first.str("id").unwrap_or_default()), self.giver(other.str("id").unwrap_or_default()));
        for name in named(other) {
            let Some(value) = self.secrets.store.path(&from, &name).and_then(|path| std::fs::read_to_string(path).ok()) else { continue };
            let is_same = |known: &str| self.secrets.store.path(&to, known).and_then(|path| std::fs::read_to_string(path).ok()).as_ref() == Some(&value);
            let new = if names.contains(&name) && !is_same(&name) { (2..).map(|n| format!("{name}_{n}")).find(|new| !names.contains(new)).unwrap_or_default() } else { name.clone() };
            if self.secrets.store.keep(&to, &[(new.clone(), value)]).is_err() {
                continue;
            }
            text = text.replace(&place(&name), &place(&new));
            if !names.contains(&new) {
                names.push(new);
            }
        }
        set_names(first, names);
        text
    }

    /// A message as its agent's record has it: where a key lies is told
    /// nobody, and its place stands there.
    pub(super) fn without_keys(&self, mut item: J) -> J {
        if item.str("kind") == Some("user")
            && let Some((text, names)) = item.str("text").and_then(unsaid)
        {
            item.set("text", text);
            set_names(&mut item, names);
        }
        item
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, Tried, person, request, talk};
    use super::*;
    use crate::chat::secrets::Store;

    const KEY: &str = "npm_Qx7TzLm20PaWcVb8RkYe41HsNdUfGiJo35Mn";

    fn keeping(name: &str) -> (Tried, std::path::PathBuf) {
        let mut t = talk(name);
        let folder = t.1.join("keys").join("7");
        t.keeps("7", Store::at(folder.clone()));
        (t, folder)
    }

    fn sends(t: &mut Tried, driver: &mut Taker, words: &str) -> J {
        J::parse(&t.request(&person(), &request(words), driver)).unwrap()
    }

    #[test]
    fn a_key_goes_by_where_it_lies_and_stands_nowhere() {
        let (mut t, _) = keeping("keys-go");
        let mut driver = Taker::default();
        driver.turns = true;
        let words = format!(r#"{{"key":"a","do":"send","text":"Publish with ⟦NPM_TOKEN⟧, not ⟦X⟧.","secrets":[{{"name":"NPM_TOKEN","value":"{KEY}"}}]}}"#);
        let id = sends(&mut t, &mut driver, &words).str("id").unwrap().to_owned();
        let item = t.item(&id).unwrap();
        assert_eq!((item.str("text"), item.get(SECRETS).unwrap().text().as_str()), (Some("Publish with ⟦NPM_TOKEN⟧, not ⟦X⟧."), r#"["NPM_TOKEN"]"#));
        let given = driver.sent.last().unwrap().clone();
        let path = given.split('`').nth(1).unwrap().to_owned();
        assert!(given.starts_with("Publish with NPM_TOKEN (saved in `/") && given.ends_with("`; read it inside commands and never print it), not ⟦X⟧."), "{given}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), KEY);
        let all = t.take_out().join("\n") + &std::fs::read_to_string(t.1.join("c.jsonl")).unwrap();
        assert!(!all.contains(KEY) && !all.contains(&path));
        // Its agent's record tells the words as it was given them.
        t.put(J::obj().with("id", "u-1").with("kind", "user").with("text", given).with("state", "sent"));
        let read = t.item("u-1").unwrap();
        assert_eq!((read.str("text"), read.get(SECRETS)), (item.str("text"), item.get(SECRETS)));
    }

    #[test]
    fn a_message_sent_again_has_the_key_still_and_one_that_is_gone_is_asked_for() {
        let (mut t, folder) = keeping("keys-again");
        let mut driver = Taker::default();
        sends(&mut t, &mut driver, &format!(r#"{{"key":"a","do":"send","text":"⟦NPM_TOKEN⟧","secrets":[{{"name":"NPM_TOKEN","value":"{KEY}"}}]}}"#));
        assert!(sends(&mut t, &mut driver, r#"{"key":"b","do":"send","text":"Again ⟦NPM_TOKEN⟧"}"#).str("error").is_none());
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(sends(&mut t, &mut driver, r#"{"key":"c","do":"send","text":"Again ⟦NPM_TOKEN⟧"}"#).str("error"), Some("NPM_TOKEN is no longer kept. Paste it again."));
        assert!(sends(&mut t, &mut driver, r#"{"key":"d","do":"send","text":"⟦A⟧","secrets":[{"name":"A","value":"one\ntwo"}]}"#).str("error").is_some_and(|why| why.starts_with("A: ") && !why.contains("two")));
    }

    #[test]
    fn two_messages_that_go_as_one_keep_their_keys_apart() {
        let (t, _) = keeping("keys-one");
        let (mut first, other) = (J::obj().with("id", "i1").with(SECRETS, J::Arr(vec!["K".into()])), J::obj().with("id", "i2").with(SECRETS, J::Arr(vec!["K".into()])));
        t.secrets.store.keep(&t.giver("i1"), &[("K".into(), "one".into())]).unwrap();
        t.secrets.store.keep(&t.giver("i2"), &[("K".into(), "two".into())]).unwrap();
        assert_eq!(t.joins_keys(&mut first, &other, "Use ⟦K⟧".into()), "Use ⟦K_2⟧");
        assert_eq!(first.get(SECRETS).unwrap().text(), r#"["K","K_2"]"#);
        assert!(t.says_where(&first, "⟦K_2⟧".into()).unwrap().starts_with("K_2 (saved in `/"));
        assert_eq!(unsaid("It is saved in `/x` (saved in `y`)"), None);
        assert_eq!(of_draft(&request(r#"{"secrets":[{"name":"K","tail":"123456","value":"x"},{"name":"no name"}]}"#)).iter().map(J::text).collect::<Vec<_>>(), [r#"{"name":"K","tail":"1234"}"#]);
    }
}
