//! What a turn tells of each Git repository of its project (docs/chat.md):
//! the one the chat's folder is in first, as a turn always told it, then the
//! others in the project's order. In a project with one repository there is
//! one part, which has no name.
use super::model::{Conversation, Item};
use crate::app::{shipping::{short, together}, text_field::visible};
use crate::chat::js::J;

/// Where a turn item keeps its checkpoints, as the chat program writes it.
pub const CHECKPOINT: &str = "checkpoint";

/// What a turn changed in one repository.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// The id the project's list has it by, its name and its folder: empty
    /// where the project had it alone.
    pub id: String,
    pub name: String,
    pub folder: String,
    /// How many files it changed there, as far as that was counted.
    pub files: Option<u64>,
    /// The trees its changes lie between: what it began with, with what a
    /// pull brought in laid over, and what it ended with.
    pub trees: Option<(String, String)>,
}

/// Each repository `turn` tells of, with where its counts are.
fn told(turn: &J) -> impl Iterator<Item = (Option<&J>, &J)> {
    let first = turn.get(CHECKPOINT);
    std::iter::once((first, turn)).chain(first.into_iter().flat_map(|first| first.arr("others")).map(|one| (Some(one), one)))
}

/// The counts of each, in the order of [`parts`].
pub fn counts(turn: &J) -> impl Iterator<Item = &J> {
    told(turn).map(|(_, counts)| counts)
}

/// The name of one of them as a row and a button say it, beside those of the
/// others.
pub fn called(turn: &J, name: &str) -> String {
    let names: Vec<String> = told(turn).filter_map(|(place, _)| place?.str("name")).map(visible).collect();
    short(&visible(name), names.iter().map(String::as_str))
}

impl Part {
    /// Which repository it is, among those of its project.
    pub fn place(&self) -> (&str, &str) {
        (&self.id, &self.folder)
    }
}

/// What turns that are shown as one changed in each repository: from where
/// the first of them that changed any there began to where the last ended.
pub fn over<'a>(turns: impl IntoIterator<Item = &'a J>) -> Vec<Part> {
    let mut all: Vec<Part> = vec![];
    for part in turns.into_iter().flat_map(parts) {
        match all.iter_mut().find(|one| one.place() == part.place()) {
            None => all.push(part),
            Some(_) if part.files == Some(0) || part.trees.is_none() => {}
            Some(one) if one.files == Some(0) || one.trees.is_none() => *one = part,
            // How many in both is not known: some may be the same.
            Some(one) => (one.trees, one.files) = (one.trees.take().zip(part.trees).map(|((from, _), (_, to))| (from, to)), None),
        }
    }
    all
}

pub fn parts(turn: &J) -> Vec<Part> {
    let part = |(place, counts): (Option<&J>, &J)| {
        let text = |key: &str| place.and_then(|place| place.str(key)).unwrap_or_default().to_owned();
        let trees = place.and_then(|place| Some((place.str("base").or_else(|| place.str("before"))?.to_owned(), place.str("after")?.to_owned())));
        Part { id: text("id"), name: text("name"), folder: text("folder"), files: counts.num("files").map(|files| files as u64), trees }
    };
    told(turn).map(part).collect()
}

/// What a turn changed in all of them together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sum {
    pub files: u64,
    pub add: u64,
    pub del: u64,
    /// The name of the one file it changed, where it is one.
    pub file: Option<String>,
    /// The names of those where it changed any, as a button says them, where
    /// the project has several.
    pub within: Vec<String>,
}

/// None where nothing was counted.
pub fn sum(turn: &J) -> Option<Sum> {
    let mut sum: Option<Sum> = None;
    for (place, counts) in told(turn) {
        let (Some(files), Some(add), Some(del)) = (counts.num("files"), counts.num("add"), counts.num("del")) else { continue };
        let sum = sum.get_or_insert_default();
        (sum.files, sum.add, sum.del) = (sum.files.saturating_add(files as u64), sum.add.saturating_add(add as u64), sum.del.saturating_add(del as u64));
        if files > 0. {
            sum.file = place.and_then(|place| place.str("file")).filter(|_| sum.files == 1).map(|file| visible(file.rsplit('/').next().unwrap_or(file)));
            sum.within.extend(place.and_then(|place| place.str("name")).map(|name| called(turn, name)));
        }
    }
    sum
}

impl Sum {
    /// Where it changed them, as the button under an answer says it: " in web
    /// and server"; from three on, or where `fits` does not hold for the
    /// names, only how many.
    pub fn place(&self, fits: impl Fn(&str) -> bool) -> String {
        let names = &self.within;
        let whole = if names.is_empty() { String::new() } else { format!(" in {}", together(names, "repositories")) };
        let count = || if names.len() > 1 { format!(" in {} repositories", names.len()) } else { String::new() };
        if fits(&whole) { whole } else { Some(count()).filter(|count| fits(count)).unwrap_or_default() }
    }
}

/// The files of one repository, as going back to before a message finds them.
#[derive(Clone, Debug, PartialEq)]
pub struct Goes {
    pub name: String,
    pub folder: String,
    /// Why they stay as they are, where no checkpoint of before is kept.
    pub stays: Option<String>,
}

/// What becomes of the files of each repository as `message` and all after it
/// go: each goes back to where the first of the turns that go began, among
/// those it is told in, as the chat's program does it.
pub fn goes(conv: &Conversation, message: &Item) -> Vec<Goes> {
    let here = std::path::Path::new(conv.folder());
    // Each by its folder: none is that of the one the chat is in, which has
    // no name in a turn from before the project had another.
    let mut all: Vec<(Option<&str>, Goes)> = Vec::new();
    for turn in conv.items.iter().filter(|item| item.kind == "turn" && item.at > message.at) {
        for (n, (place, _)) in told(&turn.j).enumerate() {
            let text = |key: &str| place.and_then(|place| place.str(key)).unwrap_or_default();
            let of = Some(text("folder")).filter(|folder| !folder.is_empty() && (n > 0 || !here.starts_with(folder)));
            let known = all.iter_mut().find(|(known, _)| *known == of);
            if let Some((_, goes)) = known {
                if goes.name.is_empty() {
                    (goes.name, goes.folder) = (text("name").to_owned(), text("folder").to_owned());
                }
                continue;
            }
            let stays = text("before").is_empty().then(|| text("why").trim().to_owned());
            all.push((of, Goes { name: text("name").to_owned(), folder: text("folder").to_owned(), stays }));
        }
    }
    all.into_iter().map(|(_, goes)| goes).collect()
}

/// Of those that go back the one a chat in `here` is in, which a turn tells
/// first: there what the person changed since goes back as well.
pub fn own<'a>(goes: &'a [Goes], here: &str) -> Option<&'a str> {
    goes.first().filter(|own| own.stays.is_none() && std::path::Path::new(here).starts_with(&own.folder)).map(|own| own.name.as_str())
}

/// The turns and notes of a chat in a project with several repositories, as
/// the tests of the chat's program and of the phones have them too.
#[cfg(test)]
pub mod told {
    use crate::chat::js::J;

    /// One of them by its name.
    pub fn of(name: &str) -> J {
        let all = J::parse(include_str!("../../../tests/chat/several.json")).expect("several.json is JSON");
        all.get(name).unwrap_or_else(|| panic!("several.json has no {name}")).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(name: &str) -> J {
        told::of(name)
    }

    #[test]
    fn a_turn_tells_what_it_changed_in_each_and_they_are_one_sum() {
        let parts = parts(&turn("turn"));
        assert_eq!(parts.iter().map(|part| (part.name.as_str(), part.files)).collect::<Vec<_>>(), [("web", Some(2)), ("server", Some(4)), ("docs", Some(0))]);
        assert!(parts.iter().all(|part| part.id.len() == 32 && part.folder.starts_with("/home/dev/")));
        assert_eq!(parts[1].trees, Some(("2".repeat(40), "5".repeat(40))));
        // The one where nothing changed is not named.
        let sum = sum(&turn("turn")).unwrap();
        assert_eq!((sum.files, sum.add, sum.del, sum.place(|_| true)), (6, 51, 9, " in web and server".into()));
        // Without room for the names it says how many, and then nothing.
        assert_eq!((sum.place(|words| !words.contains("web")), sum.place(|_| false)), (" in 2 repositories".into(), String::new()));
    }

    #[test]
    fn from_three_on_the_button_says_how_many_and_a_long_name_loses_its_middle() {
        let of = |names: &[&str]| {
            let part = |name: &str, more: &str| format!(r#"{{"name":"{name}","files":1,"add":1,"del":0{more}}}"#);
            let others: Vec<String> = names.iter().skip(1).map(|name| part(name, "")).collect();
            let first = names.first().map(|name| format!(r#","checkpoint":{}"#, part(name, &format!(r#","others":[{}]"#, others.join(",")))));
            let turn = format!(r#"{{"id":"t","kind":"turn","files":1,"add":1,"del":0{}}}"#, first.unwrap_or_default());
            sum(&J::parse(&turn).unwrap()).unwrap().place(|_| true)
        };
        assert_eq!([of(&[]), of(&["web"]), of(&["web", "server", "docs"])], ["", " in web", " in 3 repositories"]);
        assert_eq!(of(&["a-name-that-goes-on-for-long", "web"]), " in a-name-th…for-long and web");
        // Beside one that would read the same it says which it is.
        assert_eq!(of(&["customer-notifications-service", "customer-payments-service"]), " in customer-not…rvice and customer-pay…rvice");
    }

    #[test]
    fn a_project_with_one_repository_has_one_part_without_a_name() {
        let turn = J::parse(r#"{"id":"i2","kind":"turn","files":1,"add":3,"del":0,"checkpoint":{"before":"aa","base":"bb","after":"cc"}}"#).unwrap();
        assert_eq!(parts(&turn), [Part { files: Some(1), trees: Some(("bb".into(), "cc".into())), ..Part::default() }]);
        assert_eq!(sum(&turn), Some(Sum { files: 1, add: 3, ..Sum::default() }));
        // One that counted nothing has no sum, and one that runs has no trees.
        assert_eq!(sum(&J::parse(r#"{"id":"i2","kind":"turn"}"#).unwrap()), None);
        assert!(parts(&self::turn("running")).iter().all(|part| part.trees.is_none()));
    }

    #[test]
    fn each_goes_back_to_where_it_was_first_kept_and_one_that_was_not_stays() {
        let conv = |items: &[J]| {
            let mut conv = Conversation::default();
            conv.apply(&J::parse(r#"{"hello":1,"epoch":"e","folder":"/home/dev/web"}"#).unwrap());
            let user = |id: &str, at: f64| J::obj().with("id", id).with("kind", "user").with("at", at).with("text", "Go on");
            let all = [&[user("i1", 1.), user("i3", 3.)], items].concat();
            conv.apply(&J::obj().with("set", J::Arr(all)));
            conv
        };
        let said = |conv: &Conversation, id: &str| goes(conv, conv.get(id).unwrap()).into_iter().map(|one| (one.name, one.stays)).collect::<Vec<_>>();
        let both = conv(&[turn("turn"), turn("unkept")]);
        let went = |name: &str| (name.to_owned(), None);
        assert_eq!(said(&both, "i1"), [went("web"), went("server"), went("docs")]);
        assert_eq!(said(&both, "i3"), [went("web"), ("server".into(), Some("Git could not keep the files.".into())), went("docs")]);
        // A turn from before the project had another names none: the next does.
        let early = J::parse(r#"{"id":"i2","kind":"turn","at":2,"end":"done","checkpoint":{"before":"aa","after":"bb"}}"#).unwrap();
        assert_eq!(said(&conv(&[early, turn("unkept")]), "i1"), [went("web"), ("server".into(), Some("Git could not keep the files.".into())), went("docs")]);
    }

    #[test]
    fn what_a_person_changed_goes_back_only_in_the_one_the_chat_is_in() {
        let of = |name: &str, folder: &str, stays: bool| Goes { name: name.into(), folder: format!("/home/dev/{folder}"), stays: stays.then(String::new) };
        let engine = "/home/dev/web/vendor/engine";
        // One that lies in another: the other is not the chat's own.
        assert_eq!(own(&[of("engine", "web/vendor/engine", false), of("web", "web", false)], engine), Some("engine"));
        assert_eq!(own(&[of("engine", "web/vendor/engine", true), of("web", "web", false)], engine), None);
        assert_eq!(own(&[of("web", "web", false), of("server", "server", false)], "/home/dev/web/src"), Some("web"));
        // A chat above its repositories is in none of them.
        assert_eq!(own(&[of("web", "web", false), of("server", "server", false)], "/home/dev"), None);
    }
}
