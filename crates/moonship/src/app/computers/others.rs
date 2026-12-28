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
    Cut(Vec<String>),
    /// These are gone on with, and so many of them are through.
    Carrying(usize, Vec<String>),
    /// All of these went on.
    WentOn(Vec<String>),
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

impl Others {
    /// Its words, and shorter ones where there is no room for them.
    pub fn words(&self) -> [String; 2] {
        let twice = |words: String| [words.clone(), words];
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
            Others::Cut(names) if names.len() == 1 => twice(format!("Continue “{}”", visible(&names[0]))),
            Others::Cut(names) => [format!("Continue {} Cut-Off Chats", names.len()), format!("Continue {} Chats", names.len())],
            Others::Carrying(_, names) if names.len() == 1 => twice(format!("Continuing “{}”…", visible(&names[0]))),
            Others::Carrying(over, names) => {
                let at = (over + 1).min(names.len());
                [format!("Continuing {at} of {} chats…", names.len()), format!("Continuing {at} of {}…", names.len())]
            }
            Others::WentOn(names) if names.len() == 1 => twice(format!("“{}” goes on", visible(&names[0]))),
            Others::WentOn(names) => twice(format!("{} chats go on", names.len())),
        }
    }

    /// As many of its words as have room: where those with one computer's
    /// name have none, the name is cut, and what is said of it stays.
    pub fn fitting(&self, fits: impl Fn(&str) -> bool) -> String {
        let [whole, short] = self.words();
        if fits(&whole) {
            return whole;
        }
        let [name] = self.names() else { return short };
        let name = visible(name);
        // A sentence that ends in an ellipsis has that one alone.
        let cut = |n: usize| short.replacen(&name, &format!("{}…", name.chars().take(n).collect::<String>().trim_end()), 1).replace("……", "…");
        let cuts = (1..name.chars().count()).rev().map(cut);
        std::iter::once(short.clone()).chain(cuts).find(|words| fits(words)).unwrap_or(short.clone())
    }

    fn names(&self) -> &[String] {
        match self {
            Others::Behind(names) | Others::Going(_, names) | Others::Updated(names) | Others::Refused(names) | Others::Lack(names) => names,
            Others::Cut(names) | Others::Carrying(_, names) | Others::WentOn(names) => names,
        }
    }

    /// What it says under the pointer: which they are.
    pub fn tip(&self) -> String {
        let this = |name: &String| if name == "local" { crate::app::agents::this_place().to_owned() } else { visible(name) };
        let names = self.names().iter().map(this).collect::<Vec<_>>().join(", ");
        // Of so many the first few are named.
        let few = |names: &[String]| {
            let more = names.len().saturating_sub(NAMED);
            let said = names.iter().take(NAMED).map(|name| visible(name)).collect::<Vec<_>>().join("\n");
            if more > 0 { format!("{said}\nand {more} more") } else { said }
        };
        match self {
            Others::Cut(names) if names.len() == 1 => format!("{}\nIt was at work when Moonship or its computer restarted, and goes on where it left off.", few(names)),
            Others::Cut(names) => format!("{}\nThey were at work when Moonship or their computer restarted, and go on where they left off.", few(names)),
            Others::Carrying(_, names) | Others::WentOn(names) => few(names),
            Others::Behind(_) => format!("Moonship {} for {names}. What runs there goes on.", env!("CARGO_PKG_VERSION")),
            Others::Going(..) => format!("Moonship on {names}. See how each goes."),
            Others::Updated(_) => format!("Moonship on {names}"),
            Others::Refused(_) => format!("Moonship on {names}. See why, and try again."),
            Others::Lack(_) => format!("Agents on {names} are not set up for Moonship yet."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_goes_by_its_name_and_more_by_how_many_they_are() {
        let names = |of: &[&str]| of.iter().map(|name| name.to_string()).collect::<Vec<_>>();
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
            (Others::Lack(three.clone()), "Set Up Agents on 3 Computers".into(), "Set Up Agents"),
            (Others::Cut(names(&["Mend the parser"])), "Continue “Mend the parser”".into(), "Continue “Mend the parser”"),
            (Others::Cut(three.clone()), "Continue 3 Cut-Off Chats".into(), "Continue 3 Chats"),
            (Others::Carrying(0, names(&["Mend the parser"])), "Continuing “Mend the parser”…".into(), "Continuing “Mend the parser”…"),
            (Others::Carrying(1, three.clone()), "Continuing 2 of 3 chats…".into(), "Continuing 2 of 3…"),
            (Others::Carrying(3, three.clone()), "Continuing 3 of 3 chats…".into(), "Continuing 3 of 3…"),
            (Others::WentOn(three), "3 chats go on".into(), "3 chats go on"),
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
            (Others::Cut(long.clone()), "Continue “the-workshop…”"),
        ] {
            assert_eq!(others.fitting(within(cut.chars().count())), cut);
            assert_eq!(others.fitting(within(80)), others.words()[0]);
        }
        assert_eq!(Others::Behind(long.clone()).fitting(within(40)), "Update the-workshop-over-the-old-garage");
        assert_eq!(Others::Behind(vec!["studio".into(), "attic".into()]).fitting(within(5)), "Update 2 Computers");
    }
}
