//! Networks that nobody has, to try the map on and to take pictures of it:
//! in tests and in a build to try things with, never in what is released.

#[cfg(debug_assertions)]
use crate::network::Change;
use crate::network::picture::{Ask, Device, How, Id, Kind, Line, Picture, Stands};

const COMPUTERS: [(&str, Kind); 12] = [
    ("MacBook Pro", Kind::Laptop),
    ("studio", Kind::Desktop),
    ("mac-mini", Kind::Desktop),
    ("pc", Kind::Desktop),
    ("build-01", Kind::Server),
    ("atölye", Kind::Desktop),
    ("thinkpad", Kind::Laptop),
    ("nas", Kind::Server),
    ("build-02", Kind::Server),
    ("render-farm-frankfurt", Kind::Server),
    ("ışık-stüdyosu", Kind::Desktop),
    ("old-laptop", Kind::Laptop),
];

const PHONES: [(&str, Kind); 6] = [
    ("iPhone 17 Pro", Kind::Phone),
    ("iPad Air", Kind::Tablet),
    ("Galaxy Z Fold7", Kind::Fold),
    ("Pixel 10", Kind::Phone),
    ("iPhone 17 Pro 2", Kind::Phone),
    ("Çağrı’nın Büyük Tableti", Kind::Tablet),
];

pub fn computer(n: usize) -> Id {
    if n == 0 { Id::Here } else { Id::Computer(COMPUTERS[n].0.into()) }
}

pub fn phone(n: usize) -> Id {
    Id::Phone(format!("{:032x}", 0xa000 + n))
}

fn device(id: Id, (name, kind): (&str, Kind), stands: Stands) -> Device {
    Device { id, former: None, name: name.into(), kind, stands, why: String::new(), system: String::new(), moonship: "0.42.4".into(), all: false, undecided: false, older: false, ssh: false }
}

/// So many computers and phones, every phone with every computer: the first
/// phone and the fourth are here, and the first works on a second one too.
pub fn everything(computers: usize, phones: usize) -> Picture {
    let now = crate::app::computers::map::now();
    let mut devices: Vec<Device> = (0..computers).map(|n| device(computer(n), COMPUTERS[n], if n == 0 { Stands::Here } else { Stands::Online })).collect();
    let last = [Stands::Present, Stands::Seen(now.saturating_sub(86_400)), Stands::Seen(now.saturating_sub(3 * 86_400)), Stands::Present, Stands::Seen(now.saturating_sub(22 * 86_400)), Stands::Seen(now.saturating_sub(40 * 86_400))];
    devices.extend((0..phones).map(|n| Device { all: true, ssh: n == 0, ..device(phone(n), PHONES[n], last[n]) }));
    let line = |one: Id, other: Id, used: bool| Line { ends: [one, other], how: if used { How::InUse } else { How::Idle } };
    let mut lines: Vec<Line> = (1..computers).map(|n| line(Id::Here, computer(n), true)).collect();
    for (p, stands) in last.iter().enumerate().take(phones) {
        let used = if *stands != Stands::Present { 0 } else if p == 0 { 2 } else { 1 };
        lines.extend((0..computers).map(|c| line(phone(p), computer(c), c < used)));
    }
    Picture { revision: 1, devices, lines, ..Picture::default() }
}

impl Picture {
    /// The same without the line between two of its devices.
    fn without(mut self, one: &Id, other: &Id) -> Picture {
        self.lines.retain(|line| !line.joins(one, other));
        self
    }

    fn stands(mut self, id: &Id, stands: Stands) -> Picture {
        if let Some(device) = self.devices.iter_mut().find(|device| device.id == *id) {
            device.stands = stands;
        }
        self
    }
}

/// One of them by a word, or so many computers and phones: "4+2".
pub fn named(word: &str) -> Option<Picture> {
    let four = || everything(4, 2);
    Some(match word {
        "alone" => everything(1, 0),
        "first-phone" => everything(1, 1),
        "no-phone" => everything(4, 0),
        "all" => four(),
        // What the owner of one phone has the day another computer came.
        "missing" => {
            let mut few = everything(4, 1);
            for n in 1..4 {
                few = few.without(&phone(0), &computer(n));
            }
            (few.devices[4].all, few.devices[4].undecided) = (false, true);
            few
        }
        // Two phones that were connected before there was anything to decide.
        "undecided" => {
            let mut both = four();
            both.lines.retain(|line| !matches!(line.ends, [Id::Phone(_), Id::Computer(_)]));
            for phone in &mut both.devices[4..] {
                (phone.all, phone.undecided) = (false, true);
            }
            both
        }
        "half" => four().without(&phone(0), &computer(2)).without(&phone(0), &computer(3)).without(&phone(1), &computer(3)),
        "away" => {
            let mut away = four().stands(&computer(3), Stands::Away);
            away.lines.iter_mut().filter(|line| line.joins(&Id::Here, &computer(3))).for_each(|line| line.how = How::Idle);
            away
        }
        "off" => {
            let mut off = four().stands(&computer(2), Stands::Off);
            off.lines.retain(|line| !line.joins(&Id::Here, &computer(2)));
            off
        }
        "making" => {
            let mut making = four().stands(&computer(3), Stands::Away);
            for line in &mut making.lines {
                if line.joins(&Id::Here, &computer(3)) {
                    line.how = How::Making;
                }
            }
            making
        }
        "asked" => {
            let mut asked = named("missing")?;
            asked.lines.extend((1..4).map(|n| Line { ends: [phone(0), computer(n)], how: How::Asked(7) }));
            asked.asks.push(Ask { id: 7, by: "Claude Code".into(), project: "moonship".into(), phone: phone(0), adds: (1..4).map(computer).collect(), leaves: vec![], all: false, until: 0 });
            asked
        }
        // One that asks for all of many computers, and one for fewer.
        "asked-all" => {
            let mut asked = everything(9, 2);
            for n in 2..9 {
                asked = asked.without(&phone(1), &computer(n));
            }
            asked.devices[10].all = false;
            asked.lines.extend((2..9).map(|n| Line { ends: [phone(1), computer(n)], how: How::Asked(8) }));
            asked.asks.push(Ask { id: 8, by: "Codex".into(), project: String::new(), phone: phone(1), adds: (2..9).map(computer).collect(), leaves: vec![], all: true, until: 0 });
            asked
        }
        "asked-less" => {
            let mut asked = four();
            asked.asks.push(Ask { id: 9, by: "Claude Code".into(), project: "moonship".into(), phone: phone(1), adds: vec![], leaves: vec![computer(1), computer(3)], all: false, until: 0 });
            asked
        }
        "older" => {
            let mut older = four();
            for n in 1..4 {
                older = older.without(&phone(1), &computer(n));
            }
            older.devices[5].older = true;
            older.devices[5].all = false;
            (older.devices[5].name, older.devices[5].kind) = ("Phone".into(), Kind::Phone);
            older.devices[5].stands = Stands::Since(crate::app::computers::map::now().saturating_sub(22 * 86_400));
            older
        }
        // One that was connected three months ago, and has not been since.
        "shut" => {
            let mut shut = four().without(&phone(1), &computer(2)).stands(&phone(1), Stands::Seen(crate::app::computers::map::now().saturating_sub(9 * 86_400)));
            shut.devices[5].all = false;
            shut.devices[5].why = "MacBook Pro does not let iPad Air in any more. Connect it again.".into();
            shut
        }
        "unread" => {
            let mut unread = everything(4, 0);
            unread.phones_unread = Some("What this Mac knows of its phones could not be read.".into());
            unread.unread.clone_from(&unread.phones_unread);
            unread
        }
        "garbled" => {
            let mut garbled = everything(4, 1);
            let why = "What MacBook Pro knows of this phone could not be read. Remove it, and connect it again.".into();
            garbled.devices.push(Device { why, older: true, ssh: true, moonship: String::new(), ..device(phone(1), ("Phone", Kind::Phone), Stands::Since(0)) });
            garbled.lines.push(Line { ends: [phone(1), Id::Here], how: How::Idle });
            garbled.unread = Some("What this Mac knows of one of its phones could not be read.".into());
            garbled
        }
        // Nine computers, and one phone of three that has only some.
        "some" => {
            let mut some = everything(9, 3);
            some.lines.retain(|line| line.ends[0] != phone(1) || [computer(0), computer(1), computer(3)].contains(&line.ends[1]));
            some.devices[10].all = false;
            some
        }
        "many" => everything(12, 6),
        _ => {
            let (computers, phones) = word.split_once('+')?;
            let (computers, phones) = (computers.parse().ok()?, phones.parse().ok()?);
            ((1..=COMPUTERS.len()).contains(&computers) && phones <= PHONES.len()).then(|| everything(computers, phones))?
        }
    })
}

/// A network that is only in memory, for a window to be tried with: the one
/// `MOONSHIP_TEST_NETWORK` names, or the file it leads to, which may name
/// another one at any time. What is changed in it is changed, but where the
/// name ends in "!": there it is refused.
#[cfg(debug_assertions)]
#[derive(Default)]
pub struct Stage {
    named: String,
    picture: Picture,
    /// How often it was looked at since a way began to be made.
    looks: usize,
}

#[cfg(debug_assertions)]
impl Stage {
    pub fn set() -> Option<Self> {
        std::env::var_os("MOONSHIP_TEST_NETWORK").map(|_| Self::default())
    }

    /// Becomes the network that is named by now.
    fn become_named(&mut self) {
        let told = std::env::var("MOONSHIP_TEST_NETWORK").unwrap_or_default();
        let told = if told.starts_with('/') { std::fs::read_to_string(&told).unwrap_or_default().trim().to_owned() } else { told };
        if told != self.named {
            self.picture = named(told.trim_end_matches('!')).unwrap_or_default();
            self.named = told;
        }
    }

    pub fn picture(&mut self) -> Picture {
        self.become_named();
        self.looks += 1;
        if self.looks > 2 && !self.named.starts_with("making") {
            for line in self.picture.lines.iter_mut().filter(|line| line.how == How::Making) {
                line.how = How::Idle;
                for device in self.picture.devices.iter_mut().filter(|device| device.stands == Stands::Away && line.ends.contains(&device.id)) {
                    device.stands = Stands::Online;
                }
            }
        }
        self.picture.clone()
    }

    pub fn change(&mut self, change: &Change) -> Result<(), String> {
        self.become_named();
        if self.named.ends_with('!') {
            return Err("studio did not answer. Turn it on, then try again.".into());
        }
        super::made(&mut self.picture, change);
        (self.picture.revision, self.looks) = (self.picture.revision + 1, 0);
        Ok(())
    }
}
