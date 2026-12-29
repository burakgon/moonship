//! What joining a conversation at its agent's own server has in common,
//! whichever agent it is: how long things may take, what a person says on
//! its way there, and the card for what only the Terminal can answer.

use crate::chat::drive::{Event, Withdrawn};
use crate::chat::js::J;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long joining may take: a client waits for it.
pub const JOIN: Duration = Duration::from_millis(2500);

/// How much of a long conversation is read as it is joined, from its end:
/// this many items, or this many bytes of them, for as long as `read` takes;
/// and how long joining may take in all.
#[derive(Debug, Clone, Copy)]
pub struct Reads {
    pub items: usize,
    pub bytes: usize,
    pub read: Duration,
    pub join: Duration,
}

/// What a client waits for.
pub const NEWEST: Reads = Reads { items: 3000, bytes: 24 << 20, read: Duration::from_millis(1200), join: JOIN };
/// All of it, for one that is kept as its agent goes to sleep.
pub const WHOLE: Reads = Reads { items: usize::MAX, bytes: 64 << 20, read: Duration::from_secs(7), join: Duration::from_secs(9) };
/// How soon and for how long the server is looked for once it went: an
/// agent may start it anew, as for an update.
pub const AGAIN: Duration = Duration::from_millis(500);
pub const AWAY: Duration = Duration::from_secs(20);
/// How long a message may wait for the server to say that it has it.
const HEARD: Duration = Duration::from_secs(20);
/// How long the Terminal asks something this chat knows nothing of before a
/// card says so: its Status comes a moment after what the server tells.
const ASKS: Duration = Duration::from_secs(1);

/// How far a message is on its way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// It waits here, for the server or for the turn to end.
    Waits,
    /// The server was given it.
    Given,
    /// The server has it, and the agent reads it when it gets to it.
    Taken,
    /// It may have arrived.
    Unsure,
    /// It is in the conversation.
    There,
}

#[derive(Debug)]
struct Out<T> {
    item: J,
    text: String,
    /// What else goes with it.
    with: T,
    /// It goes once no turn runs.
    after: bool,
    since: Instant,
    way: Way,
}

impl<T> Out<T> {
    fn id(&self) -> String {
        self.item.str("id").unwrap_or_default().to_owned()
    }

    fn under_way(&self) -> bool {
        matches!(self.way, Way::Waits | Way::Given)
    }
}

/// A message that goes to the server now.
#[derive(Debug)]
pub struct Going<T> {
    pub uuid: String,
    pub text: String,
    pub files: Vec<J>,
    pub with: T,
}

/// What a person said here, by the id the server knows each by.
#[derive(Debug)]
pub struct Outbox<T>(HashMap<String, Out<T>>);

impl<T: Clone> Outbox<T> {
    pub fn new() -> Outbox<T> {
        Outbox(HashMap::new())
    }

    /// Puts in what `item` shows, whose words are `text`. One to go `after`
    /// the turn waits for its end.
    pub fn put(&mut self, uuid: String, item: J, text: &str, after: bool, with: T) {
        self.0.insert(uuid, Out { item, text: text.to_owned(), with, after, since: Instant::now(), way: Way::Waits });
    }

    /// Puts in one that went before this program began, as the journal has
    /// it: in the conversation, or `unsure` whether it arrived. Found there,
    /// it is not told again as another's.
    pub fn went(&mut self, uuid: String, item: J, unsure: bool, with: T) {
        let way = if unsure { Way::Unsure } else { Way::There };
        self.0.insert(uuid, Out { item, text: String::new(), with, after: false, since: Instant::now(), way });
    }

    /// Whether one waits to go.
    pub fn waits(&self) -> bool {
        self.0.values().any(|out| out.way == Way::Waits)
    }

    /// Those that wait fail, for `why`.
    pub fn refuse(&mut self, why: &str) -> Vec<Event> {
        let waiting: Vec<String> = self.0.iter().filter(|(_, out)| out.way == Way::Waits).map(|(uuid, _)| uuid.clone()).collect();
        waiting.iter().filter_map(|uuid| self.failed(uuid, why)).collect()
    }

    /// Those that wait go back to the chat's queue, as the agent sleeps: the
    /// last first, each before the one that came after it.
    pub fn give_back(&mut self) -> Vec<Event> {
        let mut waiting: Vec<(Instant, String)> = self.0.iter().filter(|(_, out)| out.way == Way::Waits).map(|(uuid, out)| (out.since, uuid.clone())).collect();
        waiting.sort_by_key(|(since, _)| std::cmp::Reverse(*since));
        waiting.iter().filter_map(|(_, uuid)| self.0.remove(uuid)).map(|out| Event::Unread(out.id())).collect()
    }

    /// Takes one out again that still waits, by the id the chat knows it by:
    /// the server never heard of it. One that it has comes back only with a
    /// stop, where at all: `has` says so.
    pub fn withdraw(&mut self, id: &str, has: Withdrawn) -> Withdrawn {
        let found = self.0.iter().find(|(_, out)| out.id() == id).map(|(uuid, out)| (uuid.clone(), out.way));
        match found {
            Some((uuid, Way::Waits)) => {
                self.0.remove(&uuid);
                Withdrawn::Done
            }
            Some((_, Way::Given | Way::Taken)) => has,
            _ => Withdrawn::No,
        }
    }

    /// A turn was stopped whose agent forgets what it was given and had not
    /// read: that is in no conversation, and waits in the chat again. The last
    /// first, each before the one that came after it.
    pub fn forgotten(&mut self) -> Vec<Event> {
        let mut unread: Vec<(Instant, String)> = self.0.iter().filter(|(_, out)| out.way == Way::Taken).map(|(uuid, out)| (out.since, uuid.clone())).collect();
        unread.sort_by_key(|(since, _)| std::cmp::Reverse(*since));
        unread.iter().filter_map(|(_, uuid)| self.0.remove(uuid)).map(|out| Event::Unread(out.id())).collect()
    }

    /// Those that go now, while no turn runs or also while one does.
    pub fn next(&mut self, idle: bool, now: Instant) -> Vec<Going<T>> {
        let goes = |(uuid, out): (&String, &mut Out<T>)| {
            (out.way, out.since) = (Way::Given, now);
            Going { uuid: uuid.clone(), text: out.text.clone(), files: out.item.arr("files").to_vec(), with: out.with.clone() }
        };
        self.0.iter_mut().filter(|(_, out)| out.way == Way::Waits && (idle || !out.after)).map(goes).collect()
    }

    /// The server says it has a message.
    pub fn taken(&mut self, uuid: &str) -> Option<Event> {
        let out = self.0.get_mut(uuid).filter(|out| !matches!(out.way, Way::Taken | Way::There))?;
        out.way = Way::Taken;
        Some(Event::Sent(out.id()))
    }

    /// The id the chat knows one by.
    pub fn id(&self, uuid: &str) -> Option<String> {
        self.0.get(uuid).map(Out::id)
    }

    /// One of these as the chat shows it once it went.
    pub fn whole(&self, uuid: &str) -> Option<J> {
        self.0.get(uuid).map(|out| out.item.clone().with("state", "sent"))
    }

    /// A message is in the conversation: whether it is one of these, and
    /// what there is to tell of it.
    pub fn found(&mut self, uuid: &str) -> Option<Option<Event>> {
        let out = self.0.get_mut(uuid)?;
        let was = std::mem::replace(&mut out.way, Way::There);
        Some(match was {
            Way::There => None,
            Way::Taken => Some(Event::Waits(out.id(), false)),
            _ => Some(Event::Sent(out.id())),
        })
    }

    /// The server took a message as a turn runs: the agent reads it later.
    pub fn read_later(&self, uuid: &str) -> Option<Event> {
        self.0.get(uuid).filter(|out| out.way == Way::Taken).map(|out| Event::Waits(out.id(), true))
    }

    /// The server did not take a message.
    pub fn failed(&mut self, uuid: &str, why: &str) -> Option<Event> {
        self.0.get(uuid).filter(|out| out.under_way())?;
        let out = self.0.remove(uuid)?;
        Some(Event::Set(out.item.with("state", "failed").with("why", why)))
    }

    /// The server did not take a message for what went with it alone: it
    /// goes again.
    pub fn again(&mut self, uuid: &str) {
        if let Some(out) = self.0.get_mut(uuid).filter(|out| out.way == Way::Given) {
            out.way = Way::Waits;
        }
    }

    /// Nobody knows whether a message arrived: it is found in the
    /// conversation if it did.
    pub fn unsure(&mut self, uuid: &str) -> Option<Event> {
        let out = self.0.get_mut(uuid).filter(|out| out.way != Way::There)?;
        out.way = Way::Unsure;
        Some(Event::Unsure(out.id()))
    }

    /// The server went with what it was given and had not read yet.
    pub fn lost(&mut self) -> Vec<Event> {
        let given: Vec<String> = self.0.iter().filter(|(_, out)| matches!(out.way, Way::Given | Way::Taken)).map(|(uuid, _)| uuid.clone()).collect();
        given.iter().filter_map(|uuid| self.unsure(uuid)).collect()
    }

    /// Tells of those that waited too long for a server that does not
    /// answer: `gone` says so.
    pub fn late(&mut self, gone: &str, now: Instant) -> Vec<Event> {
        let late: Vec<(String, Way)> = self.0.iter().filter(|(_, out)| out.under_way() && now >= out.since + HEARD).map(|(uuid, out)| (uuid.clone(), out.way)).collect();
        late.iter().filter_map(|(uuid, way)| if *way == Way::Waits { self.failed(uuid, gone) } else { self.unsure(uuid) }).collect()
    }

    /// Whether the agent has not read all the server took yet.
    pub fn unread(&self) -> bool {
        self.0.values().any(|out| out.way == Way::Taken)
    }

    /// When the next of them is late.
    pub fn wake(&self) -> Option<Instant> {
        self.0.values().filter(|out| out.under_way()).map(|out| out.since + HEARD).min()
    }

    pub fn under_way(&self) -> bool {
        self.0.values().any(Out::under_way)
    }
}

/// Whether the Terminal asks something this chat shows no card for, and the
/// card that says so.
#[derive(Debug, Default)]
pub struct Elsewhere(Option<(Instant, Option<J>)>);

impl Elsewhere {
    /// The Terminal `asks`, or no more: what there is to tell of it, the
    /// card's `title` saying that it does.
    pub fn tell(&mut self, asks: bool, title: &str, now: Instant) -> Option<Event> {
        if !asks {
            return self.0.take()?.1.map(|card| Event::Set(card.with("state", "gone")));
        }
        let (since, card) = self.0.get_or_insert((now, None));
        if card.is_some() || now < *since + ASKS {
            return None;
        }
        let item = ask_there(&format!("ask-there-{}", &crate::chat::journal_id()[..16]), title);
        *card = Some(item.clone());
        Some(Event::Set(item))
    }
}

/// The card of something an agent asks in its Terminal.
pub fn ask_there(id: &str, title: &str) -> J {
    only_there(J::obj().with("id", id).with("kind", "ask").with("state", "open").with("of", "allow").with("title", title))
}

/// A card that is answered in the Terminal only.
pub fn only_there(card: J) -> J {
    card.with("choices", J::Arr(Vec::new())).with("action", there())
}

/// The way to where the agent's own program asks the same.
pub fn there() -> J {
    J::obj().with("id", "terminal").with("name", "Show Terminal")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(events: impl IntoIterator<Item = Event>) -> Vec<String> {
        let say = |event| match event {
            Event::Sent(id) => format!("{id} sent"),
            Event::Unsure(id) => format!("{id} unsure"),
            Event::Set(item) => format!("{} {} {}", item.str("id").unwrap(), item.str("state").unwrap(), item.str("why").or_else(|| item.str("title")).unwrap_or_default()),
            other => format!("{other:?}"),
        };
        events.into_iter().map(say).collect()
    }

    #[test]
    fn a_message_is_told_as_far_as_it_is_and_never_twice() {
        let mut out: Outbox<()> = Outbox::new();
        let item = |id: &str| J::obj().with("id", id).with("text", "words");
        let now = Instant::now();
        out.put("a".into(), item("1"), "words", false, ());
        out.put("b".into(), item("2"), "words", true, ());
        let going = out.next(false, now);
        assert_eq!(going.iter().map(|one| (&*one.uuid, &*one.text)).collect::<Vec<_>>(), [("a", "words")]);
        assert!(out.next(false, now).is_empty());
        // Taken, it may take its time until the agent reads it.
        assert!(!out.unread());
        assert_eq!(told(out.taken("a")), ["1 sent"]);
        assert!(out.unread());
        assert!(out.taken("a").is_none() && out.failed("a", "no").is_none());
        assert!(told(out.late("gone", now + HEARD * 2)).iter().all(|late| late.starts_with("2 failed gone")));
        assert!(!out.under_way());
        // The server goes before it did: it may have.
        assert_eq!(told(out.lost()), ["1 unsure"]);
        assert_eq!(told(out.found("a").unwrap()), ["1 sent"]);
        assert!(!out.unread());
        assert!(out.found("a").unwrap().is_none() && out.lost().is_empty() && out.found("b").is_none());
        // One nothing is heard of is unsure, and still known when it comes.
        out.put("c".into(), item("3"), "words", true, ());
        assert_eq!(out.next(true, now).len(), 1);
        assert_eq!((out.wake(), out.under_way()), (Some(now + HEARD), true));
        assert_eq!(told(out.late("gone", now + HEARD)), ["3 unsure"]);
        assert_eq!(told(out.found("c").unwrap()), ["3 sent"]);
        out.put("d".into(), item("4"), "words", false, ());
        out.next(true, now);
        assert_eq!(told(out.failed("d", "it refused")), ["4 failed it refused"]);
    }

    #[test]
    fn what_still_waits_as_the_agent_falls_asleep_goes_back_the_last_first() {
        let mut out: Outbox<()> = Outbox::new();
        for (uuid, id) in [("c", "1"), ("a", "2"), ("b", "3")] {
            out.put(uuid.into(), J::obj().with("id", id), "words", id != "1", ());
            std::thread::sleep(Duration::from_millis(1));
        }
        // The first is given to it: only the server can say what became of
        // that.
        assert_eq!(out.next(false, Instant::now()).len(), 1);
        assert_eq!(out.give_back(), [Event::Unread("3".into()), Event::Unread("2".into())]);
        assert!(out.give_back().is_empty() && out.next(true, Instant::now()).is_empty());
        assert_eq!(told(out.lost()), ["1 unsure"]);
    }

    #[test]
    fn what_only_the_terminal_asks_is_told_once_it_lasts_and_goes_with_it() {
        let mut asks = Elsewhere::default();
        let now = Instant::now();
        assert!(asks.tell(true, "It asks.", now).is_none() && asks.tell(false, "It asks.", now).is_none());
        assert!(asks.tell(true, "It asks.", now).is_none());
        let card = told(asks.tell(true, "It asks.", now + ASKS));
        assert!(card[0].ends_with(" open It asks.") && asks.tell(true, "It asks.", now + ASKS * 2).is_none());
        assert_eq!(told(asks.tell(false, "It asks.", now + ASKS * 2)), [card[0].replace(" open ", " gone ")]);
        assert!(asks.tell(false, "It asks.", now).is_none());
    }
}
