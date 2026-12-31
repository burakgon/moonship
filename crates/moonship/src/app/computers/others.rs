//! What is said of Moonship on the other computers where it is brought up
//! to date on all of them with one press: at the head of their list, in the
//! Sidebar, on the Agents page and in Search, everywhere in the same words.
//! And what the Sidebar says of the computers whose agents do not know
//! Moonship yet, and before all that of the conversations that were cut off
//! as every program on their computer ended, as at a restart.
use super::{Link, Machine, visible};

impl Machine {
    /// Whether it is connected and has an older Moonship, with nothing being
    /// done about it: one of those that one press updates.
    pub fn behind(&self) -> bool {
        self.link == Link::Online && self.older.is_some()
    }
}

/// The ones of these that a press updates, by name.
pub fn behind(machines: &[Machine]) -> Vec<String> {
    machines.iter().filter(|machine| machine.behind()).map(|machine| machine.name.clone()).collect()
}

/// What updates these says: "Update studio", "Update 3 Computers".
pub fn update_words(names: &[String]) -> String {
    match names {
        [one] => format!("Update {}", visible(one)),
        _ => format!("Update {} Computers", names.len()),
    }
}

/// Of so many conversations the names are told.
const NAMED: usize = 8;

/// A conversation that was cut off, as the Sidebar tells of it: what it is
/// called, and the computer it is on, "local" being this one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chat {
    pub name: String,
    pub computer: String,
}

/// How Moonship on the other computers stands, as the Sidebar says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Others {
    /// These are connected and have an older one: a press updates them.
    Behind(Vec<String>),
    /// These are updated together, and so many of them are through.
    Going(usize, Vec<String>),
    /// All of these have it now.
    Updated(Vec<String>),
    /// These have not: their rows say why.
    Refused(Vec<String>),
    /// Agents of these, "local" being this one, have nothing of Moonship's:
    /// a press asks whether to set them up.
    Lack(Vec<String>),
    /// These conversations were cut off: a press goes on with all of them.
    Cut(Vec<Chat>),
    /// These are gone on with, and so many of them are through.
    Carrying(usize, Vec<Chat>),
    /// All of these went on.
    WentOn(Vec<Chat>),
}

/// What setting these up says: "Set Up Your Agents", "Set Up Agents on
/// studio", "Set Up Agents on 3 Computers".
fn set_up_words(names: &[String]) -> String {
    match names {
        [one] if one == "local" => "Set Up Your Agents".into(),
        [one] => format!("Set Up Agents on {}", visible(one)),
        _ => format!("Set Up Agents on {} Computers", names.len()),
    }
}

/// As many of these words as have room, the first or the shorter ones: where
/// those with the one `name` they are about have none, that is cut, and what is
/// said of it stays.
fn fitted([whole, short]: [String; 2], name: Option<&str>, fits: impl Fn(&str) -> bool) -> String {
    if fits(&whole) {
        return whole;
    }
    let Some(name) = name.map(visible) else { return short };
    // A sentence that ends in an ellipsis has that one alone.
    let cut = |n: usize| short.replacen(&name, &format!("{}…", name.chars().take(n).collect::<String>().trim_end()), 1).replace("……", "…");
    let cuts = (1..name.chars().count()).rev().map(cut);
    std::iter::once(short.clone()).chain(cuts).find(|words| fits(words)).unwrap_or(short.clone())
}

fn twice(words: String) -> [String; 2] {
    [words.clone(), words]
}

/// The one of these, where there is no other.
fn only<T>(all: &[T]) -> Option<&T> {
    all.first().filter(|_| all.len() == 1)
}

/// What cut a conversation off that is offered to go on with.
const CUT_OFF: &str = "Cut off by a restart";

impl Others {
    /// Its words, and shorter ones where there is no room for them.
    pub fn words(&self) -> [String; 2] {
        match self {
            Others::Behind(names) => [format!("{} · {}", update_words(names), env!("CARGO_PKG_VERSION")), update_words(names)],
            Others::Going(_, names) if names.len() == 1 => twice(format!("Updating {}…", visible(&names[0]))),
            Others::Going(over, names) => [format!("Updating {} of {} computers…", over + 1, names.len()), format!("Updating {} of {}…", over + 1, names.len())],
            Others::Updated(names) if names.len() == 1 => twice(format!("{} is updated", visible(&names[0]))),
            Others::Updated(names) => [format!("{} computers are updated", names.len()), format!("{} are updated", names.len())],
            Others::Refused(names) if names.len() == 1 => ["was not updated", "not updated"].map(|says| format!("{} {says}", visible(&names[0]))),
            Others::Refused(names) => [format!("{} computers were not updated", names.len()), format!("{} were not updated", names.len())],
            Others::Lack(names) if names.len() == 1 => twice(set_up_words(names)),
            Others::Lack(names) => [set_up_words(names), "Set Up Agents".into()],
            Others::Cut(chats) if chats.len() == 1 => twice(format!("Continue “{}”", visible(&chats[0].name))),
            Others::Cut(chats) => [format!("Continue {} Cut-Off Chats", chats.len()), format!("Continue {} Chats", chats.len())],
            Others::Carrying(_, chats) if chats.len() == 1 => twice(format!("Continuing “{}”…", visible(&chats[0].name))),
            Others::Carrying(over, chats) => {
                let at = (over + 1).min(chats.len());
                [format!("Continuing {at} of {} chats…", chats.len()), format!("Continuing {at} of {}…", chats.len())]
            }
            Others::WentOn(chats) if chats.len() == 1 => twice(format!("“{}” goes on", visible(&chats[0].name))),
            Others::WentOn(chats) => twice(format!("{} chats go on", chats.len())),
        }
    }

    /// Why it stands there, under its words and as those: nobody asked for it,
    /// and what cut the conversations off may have happened on a computer in
    /// another room. Of Moonship on the others its words say it.
    pub fn why(&self) -> Option<[String; 2]> {
        Some(match self.on()?.as_slice() {
            ["local"] => twice(CUT_OFF.into()),
            [one] => [format!("{CUT_OFF} on {}", visible(one)), format!("{} restarted", visible(one))],
            more => [format!("{CUT_OFF} on {} computers", more.len()), CUT_OFF.into()],
        })
    }

    /// The computers its conversations are on, each once.
    fn on(&self) -> Option<Vec<&str>> {
        let (Others::Cut(chats) | Others::Carrying(_, chats) | Others::WentOn(chats)) = self else { return None };
        let mut on: Vec<&str> = chats.iter().map(|chat| chat.computer.as_str()).collect();
        on.sort_unstable();
        on.dedup();
        Some(on)
    }

    /// As many of its words as have room.
    pub fn fitting(&self, fits: impl Fn(&str) -> bool) -> String {
        let name = match self {
            Others::Behind(names) | Others::Going(_, names) | Others::Updated(names) | Others::Refused(names) | Others::Lack(names) => only(names),
            Others::Cut(chats) | Others::Carrying(_, chats) | Others::WentOn(chats) => only(chats).map(|chat| &chat.name),
        };
        fitted(self.words(), name.map(String::as_str), fits)
    }

    /// And as many of those that say why.
    pub fn why_fitting(&self, fits: impl Fn(&str) -> bool) -> Option<String> {
        Some(fitted(self.why()?, only(&self.on()?).copied(), fits))
    }

    /// What it says under the pointer: which they are.
    pub fn tip(&self) -> String {
        let all = |names: &[String]| {
            let named = |name: &String| if name == "local" { crate::app::agents::this_place().to_owned() } else { visible(name) };
            names.iter().map(named).collect::<Vec<_>>().join(", ")
        };
        // Of so many the first few are named, each with its computer where that
        // is not this one.
        let few = |chats: &[Chat]| {
            let named = |chat: &Chat| if chat.computer == "local" { visible(&chat.name) } else { format!("{} · {}", visible(&chat.name), visible(&chat.computer)) };
            let more = chats.len().saturating_sub(NAMED);
            let said = chats.iter().take(NAMED).map(named).collect::<Vec<_>>().join("\n");
            if more > 0 { format!("{said}\nand {more} more") } else { said }
        };
        match self {
            Others::Cut(chats) if chats.len() == 1 => format!("{}\nIt was at work when Moonship or its computer restarted, and goes on where it left off.", few(chats)),
            Others::Cut(chats) => format!("{}\nThey were at work when Moonship or their computer restarted, and go on where they left off.", few(chats)),
            Others::Carrying(_, chats) | Others::WentOn(chats) => few(chats),
            Others::Behind(names) => format!("Moonship {} for {}. What runs there goes on.", env!("CARGO_PKG_VERSION"), all(names)),
            Others::Going(_, names) => format!("Moonship on {}. See how each goes.", all(names)),
            Others::Updated(names) => format!("Moonship on {}", all(names)),
            Others::Refused(names) => format!("Moonship on {}. See why, and try again.", all(names)),
            Others::Lack(names) => format!("Agents on {} are not set up for Moonship yet.", all(names)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These conversations, each with its computer.
    fn chats(of: &[(&str, &str)]) -> Vec<Chat> {
        of.iter().map(|(name, computer)| Chat { name: name.to_string(), computer: computer.to_string() }).collect()
    }

    #[test]
    fn one_goes_by_its_name_and_more_by_how_many_they_are() {
        let names = |of: &[&str]| of.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let (mend, cut) = (chats(&[("Mend the parser", "local")]), chats(&[("Mend the parser", "local"), ("Read the tests", "studio"), ("Plan the week", "local")]));
        let (one, three) = (names(&["studio"]), names(&["studio", "box", "attic"]));
        let version = env!("CARGO_PKG_VERSION");
        for (others, whole, short) in [
            (Others::Behind(one.clone()), format!("Update studio · {version}"), "Update studio"),
            (Others::Behind(three.clone()), format!("Update 3 Computers · {version}"), "Update 3 Computers"),
            (Others::Going(0, one.clone()), "Updating studio…".into(), "Updating studio…"),
            (Others::Going(1, three.clone()), "Updating 2 of 3 computers…".into(), "Updating 2 of 3…"),
            (Others::Updated(one.clone()), "studio is updated".into(), "studio is updated"),
            (Others::Updated(three.clone()), "3 computers are updated".into(), "3 are updated"),
            (Others::Refused(one), "studio was not updated".into(), "studio not updated"),
            (Others::Refused(three.clone()), "3 computers were not updated".into(), "3 were not updated"),
            (Others::Lack(names(&["local"])), "Set Up Your Agents".into(), "Set Up Your Agents"),
            (Others::Lack(names(&["studio"])), "Set Up Agents on studio".into(), "Set Up Agents on studio"),
            (Others::Lack(three), "Set Up Agents on 3 Computers".into(), "Set Up Agents"),
            (Others::Cut(mend.clone()), "Continue “Mend the parser”".into(), "Continue “Mend the parser”"),
            (Others::Cut(cut.clone()), "Continue 3 Cut-Off Chats".into(), "Continue 3 Chats"),
            (Others::Carrying(0, mend.clone()), "Continuing “Mend the parser”…".into(), "Continuing “Mend the parser”…"),
            (Others::Carrying(1, cut.clone()), "Continuing 2 of 3 chats…".into(), "Continuing 2 of 3…"),
            (Others::Carrying(3, cut.clone()), "Continuing 3 of 3 chats…".into(), "Continuing 3 of 3…"),
            (Others::WentOn(mend), "“Mend the parser” goes on".into(), "“Mend the parser” goes on"),
            (Others::WentOn(cut), "3 chats go on".into(), "3 chats go on"),
        ] {
            assert_eq!(others.words(), [whole, short.to_owned()]);
        }
    }

    #[test]
    fn a_long_name_is_cut_and_not_what_is_said_of_it() {
        let long = vec!["the-workshop-over-the-old-garage".to_owned()];
        let within = |n: usize| move |words: &str| words.chars().count() <= n;
        for (others, cut) in [
            (Others::Behind(long.clone()), "Update the-workshop-over-th…"),
            (Others::Going(0, long.clone()), "Updating the-workshop-over-…"),
            (Others::Updated(long.clone()), "the-workshop-over… is updated"),
            (Others::Refused(long.clone()), "the-workshop-over… not updated"),
            (Others::Lack(long.clone()), "Set Up Agents on the-wo…"),
            (Others::Cut(chats(&[(&long[0], "local")])), "Continue “the-workshop…”"),
        ] {
            assert_eq!(others.fitting(within(cut.chars().count())), cut);
            assert_eq!(others.fitting(within(80)), others.words()[0]);
        }
        assert_eq!(Others::Behind(long.clone()).fitting(within(40)), "Update the-workshop-over-the-old-garage");
        assert_eq!(Others::Behind(vec!["studio".into(), "attic".into()]).fitting(within(5)), "Update 2 Computers");
    }

    /// A person who did not see the restart asks why it is there.
    #[test]
    fn what_cut_them_off_is_said_with_the_computer_that_restarted() {
        let (here, there) = (("Mend the parser", "local"), ("Read the tests", "studio"));
        let why = |of: &[(&str, &str)]| Others::Cut(chats(of)).why().unwrap();
        assert_eq!(why(&[here]), ["Cut off by a restart"; 2]);
        for of in [&[there][..], &[there, ("Plan the week", "studio")]] {
            assert_eq!(why(of), ["Cut off by a restart on studio", "studio restarted"]);
        }
        assert_eq!(why(&[here, there, ("Plan the week", "studio")]), ["Cut off by a restart on 2 computers", "Cut off by a restart"]);
        // It stays there until all went on. Of Moonship elsewhere it is none.
        for others in [Others::Carrying(0, chats(&[there])), Others::WentOn(chats(&[there]))] {
            assert_eq!(others.why().unwrap()[0], "Cut off by a restart on studio");
        }
        assert_eq!((Others::Behind(vec!["studio".into()]).why(), Others::Lack(vec!["local".into()]).why()), (None, None));
        let long = Others::Cut(chats(&[("Mend the parser", "the-workshop-over-the-old-garage")]));
        for (room, says) in [(80, "Cut off by a restart on the-workshop-over-the-old-garage"), (45, "the-workshop-over-the-old-garage restarted"), (24, "the-workshop-… restarted")] {
            assert_eq!(long.why_fitting(|words| words.chars().count() <= room).as_deref(), Some(says));
        }
        // Under the pointer each has its computer, where that is another.
        assert_eq!(Others::Carrying(0, chats(&[here, there])).tip(), "Mend the parser\nRead the tests · studio");
        assert!(Others::Cut(chats(&[there])).tip().starts_with("Read the tests · studio\nIt was at work when "));
    }
}
