//! What is connected with what, as the window has it for the page Computers
//! and Phones: read beside the window while the page shows, and changed
//! there, one change after the other as the person made them. A change that
//! was begun is made also where the page goes meanwhile.
use super::*;
use crate::app::computers::Also;
use crate::app::question::{Question, Tone, Words};
use allowing::{Allowing, Found};
use crate::network::{
    self, Change,
    picture::{self, Id, Picture, Stands},
};

/// How long after a look the next one follows, while the page shows.
const AGAIN: Duration = Duration::from_secs(1);

/// What a look found: the network, and, where it followed a change, why that
/// was not made.
struct Seen {
    /// When it began to look.
    read: Instant,
    picture: Picture,
    changed: Option<Result<(), String>>,
}

/// Whoever looks, on a thread of its own: until nobody asks any more.
struct Looks {
    wishes: mpsc::Sender<Change>,
    seen: mpsc::Receiver<Seen>,
    /// The changes it has not told of yet.
    owed: usize,
}

#[derive(Default)]
pub(super) struct Network {
    looks: Option<Looks>,
    /// As it was last seen, for the page to be there at once when it opens
    /// again.
    last: Option<Picture>,
    /// What agents ask for.
    pub(super) allowing: Allowing,
}

/// What agents ask for now. A small file says whether they do, and only then
/// the network is read: beside the window's own thread alone.
pub(super) fn asks() -> Found {
    let read = Instant::now();
    Source::new().asks().map_or(Found { read, known: None }, |picture| Found::of(read, &picture))
}

/// The network itself; or, for tests, one that is only in memory.
struct Source {
    #[cfg(debug_assertions)]
    stage: Option<crate::app::computers::map::made_up::Stage>,
}

impl Source {
    fn new() -> Self {
        Self {
            #[cfg(debug_assertions)]
            stage: crate::app::computers::map::made_up::Stage::set(),
        }
    }

    fn picture(&mut self) -> Picture {
        #[cfg(debug_assertions)]
        if let Some(stage) = &mut self.stage {
            return stage.picture();
        }
        network::picture()
    }

    /// The network, where an agent asks for something of it.
    fn asks(&mut self) -> Option<Picture> {
        #[cfg(debug_assertions)]
        if let Some(stage) = &mut self.stage {
            return Some(stage.picture());
        }
        (!network::asks::waiting().is_empty()).then(network::picture)
    }

    fn change(&mut self, change: Change) -> Result<(), String> {
        #[cfg(debug_assertions)]
        if let Some(stage) = &mut self.stage {
            return stage.change(&change);
        }
        network::change(change)
    }
}

impl Looks {
    fn begin(view: View) -> Option<Self> {
        let (wishes, wanted) = mpsc::channel::<Change>();
        let (tell, seen) = mpsc::channel();
        let waker = view.waker();
        let look = move || {
            let mut source = Source::new();
            let (mut last, mut wish) = (None, None);
            loop {
                let changed = wish.take().map(|change| source.change(change));
                let read = Instant::now();
                let picture = source.picture();
                if changed.is_some() || last.as_ref() != Some(&picture) {
                    last = Some(picture.clone());
                    if tell.send(Seen { read, picture, changed }).is_ok() {
                        waker.wake();
                    }
                }
                wish = match wanted.recv_timeout(AGAIN) {
                    Ok(change) => Some(change),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    // What was asked for before the page went is done by now.
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                };
            }
        };
        std::thread::Builder::new().name("network".into()).spawn(look).ok()?;
        Some(Self { wishes, seen, owed: 0 })
    }
}

impl Viewer {
    /// Before each frame: what was seen of the network goes onto the page,
    /// and the page comes to what it is to show now.
    pub(super) fn tend_network(&mut self, view: View) {
        let shows = self.computers.as_ref().is_some_and(|card| card.inside.is_some());
        if shows && self.network.looks.is_none() {
            self.network.looks = Looks::begin(view);
        }
        let mut refused = Vec::new();
        let mut asks = None;
        if let Some(looks) = &mut self.network.looks {
            for Seen { read, picture, changed } in looks.seen.try_iter() {
                looks.owed -= usize::from(changed.is_some()).min(looks.owed);
                // Whoever answered an agent first has done it: a later
                // answer is none, and not wrong.
                if let Some(Err(why)) = changed.filter(|made| made.as_ref().is_err_and(|why| why != network::asks::OVER)) {
                    match &mut self.computers {
                        Some(card) if shows => card.map.refused(why),
                        // The page is gone: it is said over what is in front.
                        _ => refused.push(why),
                    }
                }
                if let Some(card) = &mut self.computers {
                    card.map.take(picture.clone());
                }
                asks = Some(Found::of(read, &picture));
                self.network.last = Some(picture);
            }
            if !shows && looks.owed == 0 {
                self.network.looks = None;
            }
        }
        for why in refused {
            self.toast_failed(view, why);
        }
        if let Some(found) = asks {
            self.asks_told(view, found);
        }
        if !shows {
            return;
        }
        let machines = self.fleet.machines(&self.connection);
        let still = native::less_motion();
        if let Some(card) = &mut self.computers
            && card.tend_map(&machines, self.size, self.glyphs.scale, still, &self.theme)
        {
            view.request_frame();
        }
    }

    /// Whether a change is not told of yet: the next frame hears of it.
    pub(super) fn network_owes(&self) -> bool {
        self.network.looks.as_ref().is_some_and(|looks| looks.owed > 0)
    }

    /// The network as it was last seen: a page that opens begins with it.
    pub(super) fn last_network(&self) -> Option<&Picture> {
        self.network.last.as_ref()
    }

    /// Has a change made that the page shows already.
    pub(super) fn change_network(&mut self, view: View, change: Change) {
        if self.network.looks.is_none() {
            self.network.looks = Looks::begin(view);
        }
        let sent = self.network.looks.as_mut().is_some_and(|looks| {
            looks.owed += 1;
            looks.wishes.send(change).is_ok()
        });
        if !sent {
            self.network.looks = None;
            let why = "It could not be changed now. Try again.";
            match &mut self.computers {
                Some(card) => card.map.refused(why.into()),
                None => self.toast_failed(view, why),
            }
        }
        view.request_frame();
    }

    /// A phone was connected: its card goes, the phone is chosen on the map
    /// as soon as it is there, and it gets the computers that were ticked.
    pub(super) fn phone_joined(&mut self, view: View, id: Id, also: Option<Also>) {
        let Some(card) = &mut self.computers else { return };
        card.listed();
        card.show_phone(id.clone());
        self.computers_over_settings(view, false);
        match also {
            Some(Also::All) => self.change_network(view, Change::All(id, true)),
            // None of them, as a person says too, and is not asked again.
            Some(Also::Some(names)) if names.is_empty() => self.change_network(view, Change::All(id, false)),
            Some(Also::Some(names)) => names.into_iter().for_each(|name| self.change_network(view, Change::Connect(id.clone(), Id::Computer(name)))),
            None => {}
        }
        view.request_frame();
    }

    /// Remove… of a phone: asked first, for it does not get in here by itself
    /// any more.
    pub(super) fn ask_to_remove_phone(&mut self, view: View, id: Id) {
        let Some(known) = self.computers.as_ref().map(|card| card.map.picture()) else { return };
        let Some(phone) = known.device(&id) else { return };
        let through: Vec<&str> = known.with(&id).into_iter().filter(|device| device.id != Id::Here).map(|device| device.name.as_str()).collect();
        let here = picture::this();
        let reaches = match through.as_slice() {
            [] => format!("It can no longer work on {here}."),
            [_, _, _, _, ..] => format!("It can no longer work on {here}, nor on the {} other computers it reaches through it.", through.len()),
            few => format!("It can no longer work on {here}, nor reach {} through it.", picture::joined(few)),
        };
        let mut lines = vec![(Tone::Plain, reaches)];
        if phone.stands == Stands::Present {
            lines.push((Tone::Busy, "It is online now, and will be disconnected.".to_owned()));
        }
        lines.push((Tone::Plain, "To use it here again, connect it again.".to_owned()));
        if phone.ssh {
            lines.push((Tone::Busy, picture::STILL_SIGNS_IN.to_owned()));
        }
        let words = Words { card: "remove-phone card", cancel: "cancel", accept: "remove" };
        let which = if phone.older { "this phone" } else { &phone.name };
        let question = Question::new(words, format!("Remove {which}?"), lines, "Remove");
        self.ask(view, confirm::Matter::RemovePhone(id), question);
    }

    /// The person said so.
    pub(super) fn remove_phone(&mut self, view: View, id: Id) {
        let change = Change::Remove(id);
        if let Some(card) = &mut self.computers {
            card.map.hope(change.clone());
        }
        self.change_network(view, change);
    }
}
