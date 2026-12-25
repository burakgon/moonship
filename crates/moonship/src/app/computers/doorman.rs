//! Who lets a phone in here, and has the card for it (`connect`) go on: on a
//! Mac Moonship's own way for phones, which runs in the App and is asked how
//! far it is while the card shows; else the password of the account, with
//! which the phone signs in by itself. What was begun ends with the card.

use super::{
    connect::{Code, Connect, Door, Step, Then},
    map::glimpse::Shown,
    phone, qr,
};
use crate::network::{
    joining::{self, Cannot, Joining, Network, Set, Stage},
    picture::Id,
};
use desktop::window::View;
use std::{
    collections::HashSet,
    sync::mpsc,
    time::{Duration, Instant},
};

type Read = mpsc::Receiver<Result<phone::Card, phone::Problem>>;

/// How often it is asked how far a phone is.
const LOOKS: Duration = Duration::from_millis(150);
/// How often a code that nobody read is made anew by itself. It holds for two
/// minutes: who has to fetch the phone first finds a good one all the same.
const ANEW: u32 = 5;

enum Way {
    /// Moonship's own.
    Direct {
        /// When it is asked next.
        next: Instant,
        /// How many more codes are made by themselves.
        anew: u32,
        networks: Vec<Network>,
        /// The network a person chose, by its address.
        over: Option<String>,
    },
    /// The password of the account: how this computer is reached is read
    /// beside the window.
    Password { reading: Option<Read>, card: Option<phone::Card> },
}

pub struct Doorman {
    way: Way,
    /// The phones there were as the card opened: one that signs in with the
    /// password is a new one.
    known: Option<HashSet<Id>>,
}

impl Drop for Doorman {
    fn drop(&mut self) {
        if let Way::Direct { .. } = self.way {
            joining::end();
        }
    }
}

fn failed(why: &str, then: Option<Then>) -> Step {
    Step::Failed { title: "Connect a Phone".into(), why: why.into(), then }
}

fn read(view: View) -> Way {
    let (tx, rx) = mpsc::channel();
    let waker = view.waker();
    let reading = std::thread::Builder::new().name("phone-code".into()).spawn(move || {
        if tx.send(phone::Card::local()).is_ok() {
            waker.wake();
        }
    });
    Way::Password { reading: reading.is_ok().then_some(rx), card: None }
}

/// The code of the password's way, as the card shows it.
fn code(card: &phone::Card) -> Step {
    let ways = (0..card.count()).map(|at| card.network(at).to_owned()).collect();
    Step::Scan(Box::new(Code { text: card.json.clone(), code: card.code.clone(), ways, way: card.selected }))
}

impl Doorman {
    /// Begins to let a phone in, and the card that shows it.
    pub fn new(view: View, here: Shown, others: Vec<Shown>) -> (Self, Connect) {
        let direct = joining::begin(None);
        let door = if direct.is_some() { Door::Digits } else { Door::Password };
        let mut connect = Connect::new(door, here, others);
        let way = match &direct {
            Some(_) => {
                view.waker().wake_after(LOOKS);
                Way::Direct { next: Instant::now() + LOOKS, anew: ANEW, networks: Vec::new(), over: None }
            }
            None => read(view),
        };
        let mut doorman = Self { way, known: None };
        if let Some(joining) = direct {
            doorman.heard(joining, &mut connect);
        }
        (doorman, connect)
    }

    /// Has the card go on as far as things are. Whether there is something
    /// new to show, and the phone once it is there. `phones` are those of
    /// the map, where that was read.
    pub fn goes_on(&mut self, view: View, connect: &mut Connect, phones: Option<HashSet<Id>>) -> (bool, Option<Id>) {
        match &mut self.way {
            Way::Direct { next, .. } => {
                let now = Instant::now();
                // Others wake the window too: only its own time counts.
                if now < *next {
                    return (false, None);
                }
                *next = now + LOOKS;
                view.waker().wake_after(LOOKS);
                match joining::look() {
                    Some(joining) => self.heard(joining, connect),
                    None if matches!(connect.step, Step::Failed { .. }) => (false, None),
                    None => (connect.comes(failed("Phones cannot connect right now. Try again.", Some(Then::Again))), None),
                }
            }
            Way::Password { reading, card } => {
                let new = phones.as_ref().and_then(|phones| match &self.known {
                    Some(known) => phones.difference(known).next().cloned(),
                    None => {
                        self.known = Some(phones.clone());
                        None
                    }
                });
                if new.is_some() {
                    return (true, new);
                }
                let read = match reading.as_ref().map(mpsc::Receiver::try_recv) {
                    None | Some(Err(mpsc::TryRecvError::Empty)) => return (false, None),
                    Some(Ok(read)) => read,
                    Some(Err(mpsc::TryRecvError::Disconnected)) => Err(phone::Problem::NoNetwork),
                };
                *reading = None;
                let step = match read {
                    Ok(read) => {
                        let step = code(&read);
                        *card = Some(read);
                        step
                    }
                    Err(problem) => {
                        let (title, why) = problem.instructions();
                        Step::Failed { title: title.into(), why: why.into(), then: Some(Then::Again) }
                    }
                };
                (connect.comes(step), None)
            }
        }
    }

    /// What Moonship's own way said, as the card shows it.
    fn heard(&mut self, joining: Joining, connect: &mut Connect) -> (bool, Option<Id>) {
        let Way::Direct { anew, networks, over, .. } = &mut self.way else { return (false, None) };
        if !joining.networks.is_empty() {
            networks.clone_from(&joining.networks);
        }
        let seen = match &connect.step {
            Step::Compare { digits, phone } | Step::Joining { digits, phone } => Some((digits.clone(), phone.clone())),
            _ => None,
        };
        let step = match joining.stage {
            Stage::Preparing => Step::Making,
            // The same code is not drawn up anew at every look.
            Stage::Shows { code, .. } if connect.text() == Some(&code) => return (false, None),
            Stage::Shows { code: text, .. } => match qr::Code::encode(text.as_bytes()) {
                Some(code) => {
                    let way = networks.iter().position(|network| network.address == joining.over).unwrap_or(0);
                    Step::Scan(Box::new(Code { text, code, ways: networks.iter().map(|network| network.name.clone()).collect(), way }))
                }
                None => failed("The name of this Mac is too long for the code. Give it a shorter one in System Settings, then try again.", Some(Then::Again)),
            },
            // The person has said so already: the phone is let in by then.
            Stage::Compares { digits, .. } if matches!(&connect.step, Step::Joining { digits: said, .. } if *said == digits) => return (false, None),
            Stage::Compares { digits, who, kind } => Step::Compare { digits, phone: Shown { kind, name: who } },
            Stage::Joins => match seen {
                Some((digits, phone)) => Step::Joining { digits, phone },
                None => return (false, None),
            },
            Stage::Done(id) => return (true, Some(id)),
            Stage::Expired if seen.is_none() && *anew > 0 && !matches!(connect.step, Step::Failed { .. }) => {
                *anew -= 1;
                let _ = joining::begin(over.as_deref());
                return (false, None);
            }
            Stage::Expired if seen.is_some() => failed("The phone is gone again, or nobody answered in time.", Some(Then::Again)),
            Stage::Expired => failed("No phone has read the code. Have yours at hand, then try again.", Some(Then::Again)),
            Stage::Failed => failed("That did not work. Is the phone on the same network? Then try again.", Some(Then::Again)),
            Stage::Cannot(why) => failed(
                why.says(),
                match why {
                    Cannot::Off => Some(Then::TurnOn),
                    Cannot::Elsewhere => None,
                    Cannot::Unreachable => Some(Then::Again),
                },
            ),
        };
        // What failed stays said until the person does something about it.
        if matches!((&connect.step, &step), (Step::Failed { .. }, Step::Failed { .. })) {
            return (false, None);
        }
        (connect.comes(step), None)
    }

    /// Once more, or turned on first: what the person chose where it failed.
    pub fn once_more(&mut self, view: View, then: Then, connect: &mut Connect) {
        connect.comes(Step::Making);
        match &mut self.way {
            Way::Direct { next, anew, over, .. } => {
                if then == Then::TurnOn {
                    let _ = joining::set(&Set::On(true));
                }
                (*next, *anew) = (Instant::now(), ANEW);
                let _ = joining::begin(over.as_deref());
                view.waker().wake();
            }
            Way::Password { .. } => self.way = read(view),
        }
    }

    /// The person said that both show the same digits.
    pub fn matches(&mut self, connect: &mut Connect) {
        let Step::Compare { digits, phone } = &connect.step else { return };
        let (digits, phone) = (digits.clone(), phone.clone());
        let said = joining::answer(&digits, true);
        connect.comes(Step::Joining { digits, phone });
        if let Some(said) = said.filter(|said| !matches!(said.stage, Stage::Compares { .. } | Stage::Done(_))) {
            self.heard(said, connect);
        }
    }

    /// Another way for the phone to come by: the code is for that one then.
    pub fn choose(&mut self, at: usize, connect: &mut Connect) {
        match &mut self.way {
            Way::Direct { networks, over, .. } => {
                let Some(network) = networks.get(at) else { return };
                *over = Some(network.address.clone());
                if let Some(joining) = joining::begin(over.as_deref()) {
                    self.heard(joining, connect);
                }
            }
            Way::Password { card, .. } => {
                if let Some(card) = card {
                    card.choose(at);
                    connect.comes(code(card));
                }
            }
        }
    }
}
