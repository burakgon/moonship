//! What is copied out of a chat's field and put into another one (0.53): the
//! files and quotes that stand in the words come along with them. The
//! clipboard has the words alone, for every other program; what goes with
//! them is remembered here, for as long as the words on the clipboard are
//! these. A file of this computer goes there as one that is chosen; one that
//! lies on the computer of another chat stays, and that is said.

use super::chips::Quote;
use super::view::Talk;
use crate::app::attached::File;
use crate::chat::js::J;
use desktop::window::{Key, modifiers};
use std::cell::RefCell;

/// What was copied last with something in it: the words as the clipboard has
/// them, what stands in them, and the computer of its chat.
#[derive(Clone, Debug, Default)]
struct Over {
    words: String,
    quotes: Vec<Quote>,
    files: Vec<J>,
    computer: String,
}

thread_local! {
    static OVER: RefCell<Option<Over>> = const { RefCell::new(None) };
}

/// Whether what stands at `mark` goes along: it is in the words that were
/// chosen, or stands over them and all of them were.
fn goes(words: &str, all: bool, mark: Option<&str>) -> bool {
    mark.map_or(all, |mark| words.contains(mark))
}

/// Whether a key copies or cuts.
fn copies(key: &Key) -> bool {
    let primary = key.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0;
    primary && !key.composing && (key.base.eq_ignore_ascii_case("c") || key.base.eq_ignore_ascii_case("x"))
}

/// The words with each place of `places` that is taken already named anew,
/// and what each is called then.
fn renamed(words: &str, places: &[Option<String>], taken: impl Fn(&str) -> bool) -> (String, Vec<Option<String>>) {
    let mut words = words.to_owned();
    let mut named: Vec<Option<String>> = Vec::new();
    for place in places {
        let free = |mark: &String| !taken(mark) && !named.contains(&Some(mark.clone()));
        let mark = place.as_ref().map(|place| {
            if free(place) {
                return place.clone();
            }
            let name = place.trim_start_matches('[').trim_end_matches(']');
            (2..).map(|n| format!("[{name} ({n})]")).find(|mark| free(mark) && !words.contains(mark.as_str())).unwrap_or_else(|| place.clone())
        });
        if let (Some(old), Some(new)) = (place, &mark)
            && old != new
        {
            words = words.replacen(old.as_str(), new, 1);
        }
        named.push(mark);
    }
    (words, named)
}

impl Talk {
    /// A key that copies or cuts in the field: before it does.
    pub(super) fn copies_by_key(&self, key: &Key) {
        if copies(key) {
            self.copies_over();
        }
    }

    /// Remembers what stands in the words chosen in the field.
    pub(super) fn copies_over(&self) {
        if self.writes_apart() {
            return;
        }
        let field = &self.composer.editor.field;
        let Some(words) = field.selected_text().filter(|words| !words.is_empty()) else { return };
        let all = words.trim() == field.value.trim();
        let over = Over {
            words: words.to_owned(),
            quotes: self.composer.quotes.iter().filter(|quote| goes(words, all, quote.mark.as_deref())).cloned().collect(),
            files: self.composer.files.iter().filter(|file| goes(words, all, file.mark.as_deref())).map(File::j).collect(),
            computer: self.route.name().to_owned(),
        };
        OVER.set(Some(over).filter(|over| !over.quotes.is_empty() || !over.files.is_empty()));
    }

    /// Words pasted that were copied out of a field: what stood in them comes
    /// along. Whether it was so.
    pub(super) fn pastes_over(&mut self, words: &str) -> bool {
        if self.writes_apart() || self.helper() || self.composer.editor.in_code() || self.line_written().is_some() {
            return false;
        }
        let Some(mut over) = OVER.with_borrow(|over| over.clone().filter(|over| over.words == words)) else { return false };
        // Back in the field they were copied in, each is there already.
        over.quotes.retain(|quote| !self.composer.quotes.iter().any(|own| own.text == quote.text && own.from == quote.from));
        let own = |file: &J| File::of(file.str("local").unwrap_or_default()).is_some_and(|file| crate::app::attached::again(&self.composer.files, &file).is_some());
        over.files.retain(|file| !own(file) && !self.composer.files.iter().any(|own| own.there && Some(own.path.to_string_lossy().as_ref()) == file.str("path")));
        if over.quotes.is_empty() && over.files.is_empty() {
            return false;
        }
        let there = over.computer == self.route.name();
        let (stays, comes): (Vec<J>, Vec<J>) = over.files.into_iter().partition(|file| !there && file.str("local").is_none());
        let places: Vec<Option<String>> = over.quotes.iter().map(|quote| quote.mark.clone()).chain(comes.iter().map(|file| file.str("mark").map(str::to_owned))).collect();
        let text = self.composer.text().to_owned();
        let (words, named) = renamed(words, &places, |mark| text.contains(mark));
        self.insert(&words);
        if !words.trim().is_empty() && !self.composer.text().contains(words.trim()) {
            // They had no room, which the field said.
            return true;
        }
        let mut named = named.into_iter();
        let mut filed = Vec::new();
        let mut room = crate::chat::TEXT_MAX.saturating_sub(self.composer.quotes.iter().map(|quote| quote.text.len()).sum());
        for mut quote in over.quotes {
            quote.mark = named.next().flatten();
            if quote.text.len() > room {
                filed.push(quote);
                continue;
            }
            room -= quote.text.len();
            // It may have come back with its place, as Undo has it.
            if quote.mark.is_none() || !self.composer.quotes.iter().any(|own| own.mark == quote.mark) {
                self.composer.quotes.push(quote);
            }
        }
        let mut sent = Vec::new();
        for (mut file, mark) in comes.into_iter().zip(named) {
            if mark.is_some() && self.composer.files.iter().any(|own| own.mark == mark) {
                continue;
            }
            if let Some(mark) = mark {
                file.set("mark", mark);
            }
            if file.str("local").is_some() {
                sent.push(file);
            } else if let Some(file) = File::there_of(&file)
                && let Err(why) = crate::app::attached::admit(&self.composer.files, &file).map(|()| self.composer.files.push(file))
            {
                self.composer.warning = Some(why);
            }
        }
        self.composer.restore.extend(sent);
        self.restore_files();
        self.composer.find_places();
        for quote in &filed {
            self.attach_quote(quote);
        }
        if let [first, others @ ..] = stays.as_slice() {
            let (name, place) = (first.str("name").unwrap_or("A file"), if over.computer == "local" { "this computer" } else { &over.computer });
            self.composer.warning = Some(match others.len() {
                0 => format!("{name} does not come along: it lies on {place}, with the other chat."),
                n => format!("{name} and {n} more do not come along: they lie on {place}, with the other chat."),
            });
        }
        self.composer.keep();
        self.say_draft(false);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place that is taken in the other field is named anew there, in the
    /// words as well, and what stands in none goes along with all of them.
    #[test]
    fn what_stands_in_the_words_keeps_a_place_of_its_own() {
        let place = |name: &str| Some(format!("[{name}]"));
        let words = "Look at [draw.rs] and [photo.png].";
        let (now, named) = renamed(words, &[place("draw.rs"), None, place("photo.png")], |mark| mark == "[draw.rs]");
        assert_eq!((now.as_str(), named), ("Look at [draw.rs (2)] and [photo.png].", vec![place("draw.rs (2)"), None, place("photo.png")]));
        assert!(goes(words, false, Some("[photo.png]")) && !goes("Look at", false, Some("[photo.png]")));
        assert!(goes("Look at", true, None) && !goes("Look at", false, None));
    }
}
