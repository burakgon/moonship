//! Keys that go with the first words of a start (0.54). The conversation is
//! not there yet as they are pasted: a client hands them over first
//! (`projects start-keys TOKEN KEYS`), under a token it made for that start,
//! and the words have `⟦NPM_TOKEN:TOKEN⟧` where each belongs. A chat takes
//! them over with its first message; an agent's own program is told where
//! they lie. They are gone after a day, as every other.

use super::{Store, valid_name, value};
use crate::chat::js::J;

const MOST: usize = 8;
const BY: &str = "start";
const TOKEN: usize = 32;

fn valid(token: &str) -> bool {
    token.len() == TOKEN && token.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn store(token: &str) -> Option<Store> {
    valid(token).then(|| Store::of(&format!("start-{token}")))
}

/// `projects start-keys TOKEN {"secrets":[{"name","value"}]}`.
pub fn keep(token: &str, keys: &str) -> Result<String, String> {
    let store = store(token).ok_or("A start is named by 32 hexadecimal digits.")?;
    let keys = J::parse(keys).ok_or("Name each key and what it is.")?;
    let keys = keys.arr("secrets");
    if keys.is_empty() || keys.len() > MOST {
        return Err(format!("A start takes up to {MOST} keys."));
    }
    let mut all: Vec<(String, String)> = Vec::new();
    for key in keys {
        let name = key.str("name").filter(|name| valid_name(name)).ok_or("A key’s name is letters, digits and underscores.")?;
        if all.iter().any(|(known, _)| known == name) {
            return Err(format!("There are two keys called {name}."));
        }
        all.push((name.to_owned(), value(key.str("value").unwrap_or_default()).map_err(|why| format!("{name}: {why}"))?.to_owned()));
    }
    store.keep(BY, &all)?;
    Ok(J::obj().with("version", 1u64).text())
}

/// The places in `text` that a start's keys have: each as it stands there,
/// its name and its token.
fn places(text: &str) -> Vec<(&str, &str, &str)> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices('⟦') {
        let after = &text[at + '⟦'.len_utf8()..];
        if let Some((inside, _)) = after.split_once('⟧')
            && let Some((name, token)) = inside.split_once(':')
            && valid_name(name)
            && valid(token)
        {
            found.push((&text[at..at + inside.len() + '⟦'.len_utf8() + '⟧'.len_utf8()], name, token));
        }
    }
    found
}

fn gone(name: &str) -> String {
    format!("{name} is no longer kept. Paste it again.")
}

/// Whether every key that `text` has a place for is still there.
pub fn stand(text: &str) -> Result<(), String> {
    places(text).into_iter().find(|(_, name, token)| !store(token).is_some_and(|store| store.has(BY, name))).map_or(Ok(()), |(_, name, _)| Err(gone(name)))
}

/// What a start said and the keys it had, each by its name.
pub type Taken = (String, Vec<(String, String)>);

/// `text` with the places of a chat's own keys, and the keys: none where it
/// has no place of a start's.
pub fn taken(text: &str) -> Result<Option<Taken>, String> {
    let places = places(text);
    if places.is_empty() {
        return Ok(None);
    }
    let (mut words, mut keys) = (text.to_owned(), Vec::<(String, String)>::new());
    for (whole, name, token) in places {
        let path = store(token).and_then(|store| store.path(BY, name));
        let kept = path.and_then(|path| std::fs::read_to_string(path).ok()).ok_or_else(|| gone(name))?;
        words = words.replace(whole, &format!("⟦{name}⟧"));
        if !keys.iter().any(|(known, _)| known == name) {
            keys.push((name.to_owned(), kept));
        }
    }
    Ok(Some((words, keys)))
}

/// `text` for an agent's own program: where each of its keys lies.
pub fn told(text: &str) -> String {
    places(text).into_iter().fold(text.to_owned(), |text, (whole, name, token)| {
        let path = store(token).and_then(|store| store.path(BY, name));
        path.map_or_else(|| text.clone(), |path| text.replace(whole, &crate::chat::talk::keys::lies(name, &path)))
    })
}

/// `text` with the places of a chat's own keys, for the page its start came
/// back to: the keys stay where they are.
pub fn own(text: &str) -> String {
    places(text).into_iter().fold(text.to_owned(), |text, (whole, name, _)| text.replace(whole, &format!("⟦{name}⟧")))
}

/// `text` as a name is made of it: a key by its name alone.
pub fn plain(text: &str) -> String {
    places(text).into_iter().fold(text.to_owned(), |text, (whole, name, _)| text.replace(whole, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn a_start_s_words_have_its_keys_by_name_and_never_themselves() {
        let words = format!("Publish it with ⟦NPM_TOKEN:{TOKEN}⟧, not ⟦NPM_TOKEN⟧ or ⟦X:12⟧.");
        assert_eq!(places(&words).iter().map(|(_, name, token)| (*name, *token)).collect::<Vec<_>>(), [("NPM_TOKEN", TOKEN)]);
        assert_eq!(plain(&words), "Publish it with NPM_TOKEN, not ⟦NPM_TOKEN⟧ or ⟦X:12⟧.");
        assert_eq!(own(&words), "Publish it with ⟦NPM_TOKEN⟧, not ⟦NPM_TOKEN⟧ or ⟦X:12⟧.");
        assert_eq!(taken("Nothing here"), Ok(None));
        assert_eq!(told("Nothing here"), "Nothing here");
        // One that is not there any more holds the start.
        let gone = format!("⟦NOT_KEPT:{}⟧", "f".repeat(32));
        assert_eq!(stand(&gone), Err("NOT_KEPT is no longer kept. Paste it again.".into()));
        assert!(taken(&gone).is_err());
        for wrong in ["", "{}", r#"{"secrets":[]}"#, r#"{"secrets":[{"name":"a b","value":"x"}]}"#, r#"{"secrets":[{"name":"A","value":""}]}"#] {
            assert!(keep(TOKEN, wrong).is_err());
        }
        assert!(keep("../x", r#"{"secrets":[{"name":"A","value":"x"}]}"#).is_err());
    }
}
