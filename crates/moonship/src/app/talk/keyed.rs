//! A key that is pasted among a person's words (0.53). In the field stands its
//! name, `⟦NPM_TOKEN⟧`, drawn as one thing with its last letters, and that is
//! all a draft, another device and the message itself have of it. The key is
//! held here, in memory alone, and goes beside the message to the program,
//! which puts it where only this account reads (`chat::talk::keys`).

use super::composer::Composer;
use super::markdown::{Block, CODE, Span};
use super::model::Item;
use super::placed::Mark;
use super::view::Talk;
use crate::app::multiline::pieces::Sort;
use crate::chat::js::J;
use crate::chat::secrets::{forms, valid_name};

/// The keys that go with a message, in a request, a draft and on its item.
const SECRETS: &str = "secrets";
/// So many are held of what was sent and taken out before.
const HELD: usize = 40;
/// How much of a key is shown.
const TAIL: usize = 4;

/// One key of a field.
#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    name: String,
    /// Its last letters; none where nobody told them.
    tail: String,
    /// None where another window or device has it, or one that is closed.
    value: Option<String>,
    /// It was of a draft that was sent or put aside: its name is free, and it
    /// is there again with that draft.
    before: bool,
}

/// It says which key it is, and never the key.
impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Key({}, {})", self.name, if self.value.is_some() { "here" } else { "not here" })
    }
}

impl Key {
    /// As a draft tells it, and a message its names alone.
    fn told(j: &J) -> Option<Key> {
        let name = j.as_str().or_else(|| j.str("name")).filter(|name| valid_name(name))?;
        let tail = j.str("tail").unwrap_or_default().chars().filter(|c| !c.is_control()).take(TAIL).collect();
        Some(Key { name: name.to_owned(), tail, value: None, before: false })
    }

    /// As a request gives it: by its name alone where it is not here.
    fn given(&self) -> J {
        let told = J::obj().with("name", self.name.as_str());
        if let Some(value) = &self.value { told.with("value", value.as_str()) } else { told }
    }

    fn mark(&self) -> Mark {
        let shown = if self.tail.is_empty() { self.name.clone() } else { format!("{} •••• {}", self.name, self.tail) };
        let whole = match self.value {
            Some(_) => "The agent is told where this key lies, and it stands nowhere in the chat",
            None => "This key is not in this window: paste it again where the chat keeps it no more",
        };
        Mark { words: place(&self.name), sort: Sort::Key, whole: whole.into(), shown: Some(shown) }
    }
}

fn place(name: &str) -> String {
    format!("⟦{name}⟧")
}

/// The name a place in the words has.
pub(super) fn named(place: &str) -> Option<&str> {
    place.strip_prefix('⟦')?.strip_suffix('⟧').filter(|name| valid_name(name))
}

/// The last letters of a key: none of one so short that they would tell it.
fn tail(value: &str) -> String {
    let long = value.chars().count();
    if long < 4 * TAIL { String::new() } else { value.chars().skip(long - TAIL).collect() }
}

/// Keys as a request gives them.
pub fn given(keys: &[Key]) -> J {
    J::Arr(keys.iter().map(Key::given).collect())
}

/// `words` where the place of each of `keys` says which start it is of.
pub fn of_start(words: &str, keys: &[Key], token: &str) -> String {
    keys.iter().fold(words.to_owned(), |words, key| words.replace(&place(&key.name), &format!("⟦{}:{token}⟧", key.name)))
}

/// `words` as a name is made of them: each key by its name alone.
pub fn plain<'a>(words: &'a str, keys: &[Key]) -> std::borrow::Cow<'a, str> {
    keys.iter().fold(words.into(), |words, key| if words.contains(&place(&key.name)) { words.replace(&place(&key.name), &key.name).into() } else { words })
}

/// Whether a name is one that a pasted key gets: words between such signs that
/// somebody wrote are none.
fn of_a_key(name: &str) -> bool {
    name.contains('_') && !name.contains(|c: char| c.is_ascii_lowercase())
}

/// The places of a sent message's keys, each as a word of its own.
pub(super) fn drawn(blocks: &mut [Block], item: &Item) {
    let names: Vec<&str> = item.j.arr(SECRETS).iter().filter_map(J::as_str).collect();
    if !names.is_empty() {
        super::paths::each_span(blocks, &|span| apart(span, &names));
    }
}

fn apart(span: Span, names: &[&str]) -> Vec<Span> {
    if span.link.is_some() || span.drawn.is_some() || span.style & CODE != 0 {
        return vec![span];
    }
    let part = |from: usize, to: usize, style| Span { text: span.text[from..to].to_owned(), style, src: span.src + from, end: if to == span.text.len() { span.end } else { span.src + to }, link: None, drawn: None };
    let (mut parts, mut at) = (Vec::new(), 0);
    for (opens, sign) in span.text.match_indices('⟦') {
        let name = opens + sign.len();
        let Some(long) = span.text[name..].find('⟧').filter(|long| names.contains(&&span.text[name..name + long])) else { continue };
        if opens > at {
            parts.push(part(at, opens, span.style));
        }
        parts.push(part(name, name + long, span.style | CODE));
        at = name + long + '⟧'.len_utf8();
    }
    if at < span.text.len() {
        parts.push(part(at, span.text.len(), span.style));
    }
    parts
}

impl Composer {
    /// The key whose place `name` is: the one of this draft, or the last that
    /// was called so before.
    fn key(&self, name: &str) -> Option<&Key> {
        let all = || self.keys.iter().rev().filter(|key| key.name == name);
        all().find(|key| !key.before).or_else(|| all().next())
    }

    /// The keys that have a place in the words, each once and in their order.
    fn placed_keys(&self) -> Vec<&Key> {
        let mut keys: Vec<&Key> = Vec::new();
        for (at, _) in self.text().match_indices('⟦').filter(|_| !self.keys.is_empty()) {
            let end = self.text()[at..].find('⟧').map(|end| at + end + '⟧'.len_utf8());
            if let Some(key) = end.and_then(|end| self.key(named(&self.text()[at..end])?))
                && !keys.iter().any(|known| known.name == key.name)
            {
                keys.push(key);
            }
        }
        keys
    }

    pub(super) fn key_marks(&self) -> Vec<Mark> {
        self.placed_keys().into_iter().map(Key::mark).collect()
    }

    /// `draft` with what a draft tells of its keys: never one itself.
    pub(super) fn with_keys(&self, mut draft: J) -> J {
        let keys: Vec<J> = self.placed_keys().into_iter().map(|key| J::obj().with("name", key.name.as_str()).with("tail", key.tail.as_str())).collect();
        if !keys.is_empty() {
            draft.set(SECRETS, J::Arr(keys));
        }
        draft
    }

    /// `request` with the keys that go with its message, and of one that is
    /// not here its name.
    pub(super) fn gives_keys(&self, mut request: J) -> J {
        let keys: Vec<J> = self.placed_keys().into_iter().map(Key::given).collect();
        if !keys.is_empty() {
            request.set(SECRETS, J::Arr(keys));
        }
        request
    }

    /// The keys that go with the words, for a start.
    pub(in crate::app) fn keys_to_go(&self) -> Vec<Key> {
        self.placed_keys().into_iter().cloned().collect()
    }

    /// The key of the words that no window has any more, by its name.
    pub(in crate::app) fn key_gone(&self) -> Option<&str> {
        self.placed_keys().into_iter().find(|key| key.value.is_none()).map(|key| key.name.as_str())
    }

    /// The words of New Work stand in the field again, with the keys that were
    /// kept with them. After the window was closed only their names are left.
    pub(in crate::app) fn keys_again(&mut self, kept: Vec<Key>) {
        self.keys = kept;
        let text = self.text().to_owned();
        for (at, _) in text.match_indices('⟦') {
            let end = text[at..].find('⟧').map(|end| at + end + '⟧'.len_utf8());
            if let Some(name) = end.and_then(|end| named(&text[at..end])).filter(|name| of_a_key(name))
                && self.key(name).is_none()
            {
                self.keys.push(Key { name: name.to_owned(), tail: String::new(), value: None, before: false });
            }
        }
    }

    /// What stands in the field was sent, or is another draft.
    pub(super) fn forget_keys(&mut self) {
        self.keys.iter_mut().for_each(|key| key.before = true);
        let more = self.keys.len().saturating_sub(HELD);
        self.keys.drain(..more);
    }

    /// The keys of a draft that comes into the field: those that are held
    /// here are whole.
    pub(super) fn takes_keys(&mut self, draft: &J) {
        for told in draft.arr(SECRETS).iter().filter_map(Key::told) {
            let is = |key: &Key| key.name == told.name && (key.tail == told.tail || told.tail.is_empty());
            let held = self.keys.iter().rposition(|key| is(key) && key.value.is_some()).map(|at| self.keys.remove(at));
            self.keys.push(Key { before: false, ..held.unwrap_or(told) });
        }
    }

    /// The name that a new key is given: its own, or with a number where
    /// another of this draft, or of one that is still on its way, has that.
    fn name_for(&self, name: &str, value: &str) -> String {
        let on_its_way = |name: &str| self.in_flight.iter().any(|sent| sent.draft.arr(SECRETS).iter().any(|key| key.str("name") == Some(name)));
        let free = |name: &String| {
            match self.keys.iter().rev().find(|key| key.name == *name && !key.before) {
                Some(key) => key.value.as_deref().is_none_or(|known| known == value),
                None => !on_its_way(name) && !self.text().contains(&place(name)),
            }
        };
        std::iter::once(name.to_owned()).chain((2..).map(|n| format!("{name}_{n}"))).find(free).unwrap_or_else(|| name.to_owned())
    }

    /// Puts a key at the caret, first as it was pasted and then as its name,
    /// so that one Undo has the words back. The one of that name that is not
    /// here is this one from now on, where it stands. False where it has no
    /// room.
    pub(in crate::app) fn put_key(&mut self, found: &forms::Found) -> bool {
        let name = self.name_for(&found.name, &found.value);
        let key = Key { name: name.clone(), tail: tail(&found.value), value: Some(found.value.clone()), before: false };
        let words = place(&name);
        if let Some(lost) = self.keys.iter_mut().rev().find(|key| key.name == name && !key.before && key.value.is_none())
            && self.editor.field.value.contains(&words)
        {
            *lost = key;
            return true;
        }
        let field = &self.editor.field;
        let from = field.selection().map_or(field.cursor, |(from, _)| from);
        self.editor.apart();
        if !self.editor.insert(&found.line) {
            return false;
        }
        let to = self.editor.field.cursor;
        self.keys.retain(|known| known.name != name || known.before);
        self.keys.push(key);
        self.editor.apart();
        let after = &self.editor.field.value[to..];
        let blank = if after.starts_with(|c: char| c.is_whitespace() || c.is_ascii_punctuation()) { "" } else { " " };
        self.editor.put(from..to, &format!("{words}{blank}"));
        true
    }
}

/// What the menu of a key in the field offers.
fn menu(name: &str, here: bool) -> Vec<(String, bool, String)> {
    let mut lines = Vec::new();
    if here {
        lines.push(("Paste as Words".to_owned(), false, format!("key-words:{name}")));
        lines.push((String::new(), false, String::new()));
    }
    lines.push(("Remove".to_owned(), false, format!("unkey:{name}")));
    lines
}

impl Talk {
    /// Whether what is pasted now is of a message that can take a key.
    fn takes_a_key(&self) -> bool {
        self.can(SECRETS) && !self.helper() && !self.writes_apart() && !self.question_shown() && !self.composer.bang && !self.composer.editor.in_code()
    }

    /// A key pasted alone is its name in the words; whether it was one.
    pub(super) fn pastes_key(&mut self, text: &str) -> bool {
        if text.len() > 4096 || text.trim().contains('\n') || !self.takes_a_key() || self.line_written().is_some() {
            return false;
        }
        let Some(found) = forms::key(text.trim()) else { return false };
        if !self.composer.put_key(&found) {
            self.composer.warning = Some("A message says at most 1 MB.".into());
        }
        self.composer.recall = None;
        self.after_edit();
        self.pasted_whole();
        true
    }

    pub(super) fn key_menu(&self, name: &str) -> Vec<(String, bool, String)> {
        menu(name, self.composer.key(name).is_some_and(|key| key.value.is_some()))
    }

    /// A choice of that menu.
    pub(super) fn key_picked(&mut self, picked: &str) {
        let Some((what, name)) = picked.split_once(':') else { return };
        let Some(at) = self.composer.text().find(&place(name)) else { return };
        let mut piece = at..at + place(name).len();
        let words = match what {
            "key-words" => {
                let Some(value) = self.composer.key(name).and_then(|key| key.value.clone()) else { return };
                value
            }
            _ => {
                let text = self.composer.text();
                let blank = text[..at].chars().next_back().is_none_or(char::is_whitespace) && text[piece.end..].starts_with(' ');
                piece.end += usize::from(blank);
                String::new()
            }
        };
        self.composer.editor.apart();
        self.composer.editor.put(piece, &words);
        self.composer.editor.apart();
        self.after_edit();
        if what == "key-words" {
            self.composer.warning = Some("The whole key stands in your draft now, and will in the chat once you send it.".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "npm_QX7TzLm20PaWcVb8RkYe41HsNdUfGiJo35Mn";
    const OTHER: &str = "npm_ZX7TzLm20PaWcVb8RkYe41HsNdUfGiJo35Kw";

    fn put(c: &mut Composer, key: &str) {
        assert!(c.put_key(&forms::key(key).unwrap()));
        c.settle_places();
    }

    fn sent(c: &Composer) -> String {
        c.gives_keys(J::obj()).text()
    }

    /// In the words is its name alone, a second one has a name of its own, the
    /// same one again has the same, and Undo has the words back and then
    /// nothing.
    #[test]
    fn a_key_pasted_stands_in_the_words_by_its_name() {
        let mut c = Composer::new(None);
        c.set("Publish with ");
        put(&mut c, KEY);
        assert_eq!(c.text(), "Publish with ⟦NPM_TOKEN⟧ ");
        assert_eq!(c.draft().text(), r#"{"text":"Publish with ⟦NPM_TOKEN⟧ ","secrets":[{"name":"NPM_TOKEN","tail":"35Mn"}]}"#);
        assert_eq!(c.draft().text(), c.shared().text());
        assert_eq!(sent(&c), format!(r#"{{"secrets":[{{"name":"NPM_TOKEN","value":"{KEY}"}}]}}"#));
        let drawn = c.editor.things();
        assert_eq!((drawn.len(), drawn[0].sort, drawn[0].name.as_str()), (1, Sort::Key, "NPM_TOKEN •••• 35Mn"));
        put(&mut c, OTHER);
        put(&mut c, KEY);
        assert_eq!(c.text(), "Publish with ⟦NPM_TOKEN⟧ ⟦NPM_TOKEN_2⟧ ⟦NPM_TOKEN⟧ ");
        assert_eq!(c.editor.things().len(), 3);
        c.editor.undo(false);
        c.settle_places();
        assert_eq!(c.text(), format!("Publish with ⟦NPM_TOKEN⟧ ⟦NPM_TOKEN_2⟧ {KEY}"));
        c.editor.undo(false);
        assert_eq!(c.text(), "Publish with ⟦NPM_TOKEN⟧ ⟦NPM_TOKEN_2⟧ ");
        assert!(!format!("{:?}", c.keys).contains("npm_"));
    }

    /// A draft that comes back has its keys as long as the window is open; one
    /// of another device has their names, and is given the key where it is
    /// pasted again.
    #[test]
    fn a_draft_has_its_keys_again_and_a_name_without_one_takes_it() {
        let mut c = Composer::new(None);
        put(&mut c, KEY);
        let draft = c.draft();
        c.clear();
        assert_eq!(sent(&c), "{}");
        put(&mut c, OTHER);
        assert_eq!((c.text(), sent(&c)), ("⟦NPM_TOKEN⟧ ", format!(r#"{{"secrets":[{{"name":"NPM_TOKEN","value":"{OTHER}"}}]}}"#)));
        c.take(&draft);
        assert_eq!(sent(&c), format!(r#"{{"secrets":[{{"name":"NPM_TOKEN","value":"{KEY}"}}]}}"#));
        let mut c = Composer::new(None);
        c.take(&draft);
        assert_eq!((c.draft().text(), sent(&c).as_str()), (draft.text(), r#"{"secrets":[{"name":"NPM_TOKEN"}]}"#));
        put(&mut c, OTHER);
        assert_eq!((c.text(), sent(&c)), ("⟦NPM_TOKEN⟧ ", format!(r#"{{"secrets":[{{"name":"NPM_TOKEN","value":"{OTHER}"}}]}}"#)));
        // A message that waits tells the names alone.
        c.take(&J::parse(r#"{"text":"With ⟦AWS_KEY⟧","secrets":["AWS_KEY"]}"#).unwrap());
        assert_eq!((sent(&c).as_str(), c.editor.things()[0].name.as_str()), (r#"{"secrets":[{"name":"AWS_KEY"}]}"#, "AWS_KEY"));
    }

    /// New Work hands its keys over apart, the words say which start each is
    /// of, and a name has none of the signs. One that no window has any more
    /// is known by its name.
    #[test]
    fn the_words_of_a_start_say_whose_its_keys_are() {
        let mut c = Composer::new(None);
        c.set("Publish with ");
        put(&mut c, KEY);
        let (words, keys) = (c.text().to_owned(), c.keys_to_go());
        assert_eq!(given(&keys).text(), format!(r#"[{{"name":"NPM_TOKEN","value":"{KEY}"}}]"#));
        assert_eq!(of_start(&words, &keys, "0f"), "Publish with ⟦NPM_TOKEN:0f⟧ ");
        assert_eq!(plain(&words, &keys), "Publish with NPM_TOKEN ");
        assert_eq!((c.key_gone(), format!("{keys:?}").contains("npm_")), (None, false));
        let mut again = Composer::new(None);
        again.set(&words);
        again.keys_again(keys);
        assert_eq!((again.key_gone(), again.keys_to_go().len()), (None, 1));
        again.set("With ⟦NPM_TOKEN⟧ and ⟦e⟧");
        again.keys_again(Vec::new());
        assert_eq!((again.key_gone(), again.keys_to_go().len()), (Some("NPM_TOKEN"), 1));
    }

    /// Words that look like a place and have no key are words.
    #[test]
    fn a_place_nobody_gave_a_key_for_is_words() {
        let mut c = Composer::new(None);
        c.set("⟦X⟧ ⟦not a name⟧ ⟦");
        c.settle_places();
        assert!(c.editor.things().is_empty() && sent(&c) == "{}" && c.draft().get(SECRETS).is_none());
    }

    /// In the message that was sent it is a word of its own, and what stands
    /// there without a key is as it was typed.
    #[test]
    fn a_sent_message_has_the_name_as_one() {
        let text = "Use ⟦NPM_TOKEN⟧, not ⟦X⟧.";
        let item = Item::of(J::parse(&format!(r#"{{"id":"u","kind":"user","text":"{text}","secrets":["NPM_TOKEN"]}}"#)).unwrap(), 1).unwrap();
        let mut blocks = super::super::markdown::typed(text, 0);
        drawn(&mut blocks, &item);
        let Block::Paragraph(spans) = &blocks[0] else { panic!("{blocks:?}") };
        assert_eq!(spans.iter().map(|span| (span.text.as_str(), span.style & CODE != 0)).collect::<Vec<_>>(), [("Use ", false), ("NPM_TOKEN", true), (", not ⟦X⟧.", false)]);
        assert_eq!(&text[spans[2].src..], ", not ⟦X⟧.");
    }
}
