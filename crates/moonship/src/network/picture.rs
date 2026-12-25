//! What the map in Settings shows and `moonship network` tells: the
//! computers, the phones, the lines between them, how each of these stands,
//! and what an agent asks to have changed. `network::picture` reads it from
//! what this computer keeps; nothing in this file reads or changes anything.
//!
//! The words are here as well, so that the map's bar, the command and the
//! question a person is asked say the same thing the same way.

use crate::chat::js::J;

/// What a device is, which is how it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Laptop,
    Desktop,
    Server,
    Phone,
    /// A phone that folds.
    Fold,
    Tablet,
}

impl Kind {
    const WORDS: [(Kind, &str); 6] =
        [(Kind::Laptop, "laptop"), (Kind::Desktop, "desktop"), (Kind::Server, "server"), (Kind::Phone, "phone"), (Kind::Fold, "fold"), (Kind::Tablet, "tablet")];

    /// As the messages and `--json` name it.
    pub fn word(self) -> &'static str {
        Self::WORDS.iter().find(|(kind, _)| *kind == self).map_or("", |(_, word)| word)
    }

    pub fn read(word: &str) -> Option<Self> {
        Self::WORDS.iter().find(|(_, known)| *known == word).map(|(kind, _)| *kind)
    }

    /// One that is held in the hand: the lower row of the map.
    pub fn held(self) -> bool {
        matches!(self, Kind::Phone | Kind::Fold | Kind::Tablet)
    }
}

/// Which device: the same as long as it is there, also when it gets another
/// name. Never shown.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    /// This computer.
    Here,
    /// Another one, by the name it is saved under.
    Computer(String),
    /// A phone, by what it told of itself, or for one that never told
    /// anything by its certificate: 32 hexadecimal digits either way.
    Phone(String),
}

/// How a device stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// This computer itself.
    Here,
    /// Another computer, and the connection with it is there.
    Online,
    /// One that is wanted: Moonship tries to reach it.
    Away,
    /// One that a person disconnected.
    Off,
    /// A phone that is connected now.
    Present,
    /// A phone that was last here then, in seconds since 1970.
    Seen(u64),
    /// A phone with an older app, which tells nothing of itself: it was
    /// connected then, and that is all that is known; 0 where not even
    /// that is.
    Since(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: Id,
    /// What a phone was known by before it said who it is, made of the
    /// certificate that it came with last: whoever means it by that goes on
    /// meaning this one.
    pub former: Option<Id>,
    /// What it is called, told apart from every other one.
    pub name: String,
    pub kind: Kind,
    pub stands: Stands,
    /// Why another computer is not reached, as a sentence. Empty otherwise.
    pub why: String,
    /// "macOS", "Linux", "iOS 27.3". Empty where nobody told.
    pub system: String,
    /// The version of Moonship on it. Empty where nobody told.
    pub moonship: String,
    /// A phone that has all computers, also one that is added later.
    pub all: bool,
    /// A phone whose app is too old to reach a computer through this one.
    pub older: bool,
    /// A phone that has signed in over SSH, or may have: once it is removed it
    /// still can (`STILL_SIGNS_IN`).
    pub ssh: bool,
}

/// What a person is told last before such a phone is removed: whoever lost it
/// has more to do than that.
pub const STILL_SIGNS_IN: &str = "It can still sign in over SSH with your account’s password or key. If you lost it, change them too.";

/// How a line stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Something goes over it now.
    InUse,
    /// The two are connected, and nothing goes over it now: also where one of
    /// them is away, perhaps for days.
    Idle,
    /// The way is being made at this moment.
    Making,
    /// An agent asks for it: the number of its question (`Ask::id`).
    Asked(u64),
}

/// Two devices that are connected, or may be in a moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// A phone before a computer, and this computer before another.
    pub ends: [Id; 2],
    pub how: How,
}

impl Line {
    pub fn joins(&self, one: &Id, other: &Id) -> bool {
        let [a, b] = &self.ends;
        (a, b) == (one, other) || (a, b) == (other, one)
    }

    /// The other end of it, where `id` is one.
    pub fn other(&self, id: &Id) -> Option<&Id> {
        match &self.ends {
            [one, other] if one == id => Some(other),
            [one, other] if other == id => Some(one),
            _ => None,
        }
    }

    /// Whether the two are connected, and not only asked for.
    pub fn connected(&self) -> bool {
        !matches!(self.how, How::Asked(_))
    }

    /// The line between a phone and this computer: it goes only with the
    /// phone itself, which is removed.
    pub fn firm(&self) -> bool {
        matches!(&self.ends, [Id::Phone(_), Id::Here] | [Id::Here, Id::Phone(_)])
    }
}

/// What an agent asks a person to allow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub id: u64,
    /// Who asks, as it is called: "Claude Code".
    pub by: String,
    /// The project it works in. Empty where it works in none.
    pub project: String,
    pub phone: Id,
    /// The computers the phone would get, and those it would lose.
    pub adds: Vec<Id>,
    pub leaves: Vec<Id>,
    /// It asks for all computers, also one that is added later.
    pub all: bool,
    /// When it ends with no answer, in seconds since 1970.
    pub until: u64,
}

/// What is chosen on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen<'a> {
    Nothing,
    Device(&'a Id),
    Line(&'a Id, &'a Id),
}

/// All of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    /// Rises with every change.
    pub revision: u64,
    /// This computer, the others in the order they were added, then the
    /// phones in the order they were connected.
    pub devices: Vec<Device>,
    pub lines: Vec<Line>,
    /// The oldest first.
    pub asks: Vec<Ask>,
    /// Why what is kept of the phones could not be read, all or some of it,
    /// as a sentence: then those are missing here, and that has to be said.
    pub unread: Option<String>,
}

const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// This computer as a sentence names it.
pub fn this() -> &'static str {
    if cfg!(target_os = "macos") { "this Mac" } else { "this computer" }
}

/// The same at the head of a sentence, and alone.
pub fn this_one() -> &'static str {
    if cfg!(target_os = "macos") { "This Mac" } else { "This computer" }
}

/// "studio", "studio and pc", "studio, mac-mini and pc".
pub fn joined(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [before @ .., last] => format!("{} and {last}", before.join(", ")),
    }
}

/// As `joined`, and of many only the first ones: "a, b, c and 4 more".
fn some(names: &[&str]) -> String {
    match names {
        [a, b, c, rest @ ..] if rest.len() > 1 => format!("{a}, {b}, {c} and {} more", rest.len()),
        _ => joined(names),
    }
}

/// A day as a person counts back to it from `now`, both in seconds since
/// 1970, where the clock is `offset` seconds east of Greenwich: "Today",
/// "Yesterday", "Monday", "3 December", "3 December 2025".
pub fn day(at: u64, now: u64, offset: i64) -> String {
    let count = |at: u64| i64::try_from(at).unwrap_or(i64::MAX / 2).saturating_add(offset).div_euclid(86_400);
    let (then, today) = (count(at), count(now));
    match today - then {
        // One a little ahead is of a clock that was set back since.
        ..=0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        2..=6 => WEEKDAYS[(then + 4).rem_euclid(7) as usize].to_owned(),
        _ => {
            let civil = |days: i64| crate::crash::civil(u64::try_from(days).unwrap_or(0));
            let ((year, month, date), (this_year, ..)) = (civil(then), civil(today));
            let month = MONTHS[usize::try_from(month).unwrap_or(1).clamp(1, 12) - 1];
            if year == this_year { format!("{date} {month}") } else { format!("{date} {month} {year}") }
        }
    }
}

impl Device {
    /// The quiet line under its name: "This Mac", "Online", "Away",
    /// "Yesterday". A phone that is here has the word of a computer that is.
    pub fn quiet(&self, now: u64, offset: i64) -> String {
        match self.stands {
            Stands::Here => this_one().to_owned(),
            Stands::Online | Stands::Present => "Online".to_owned(),
            Stands::Away => "Away".to_owned(),
            Stands::Off => "Not connected".to_owned(),
            Stands::Seen(at) => day(at, now, offset),
            // Its record cannot be read.
            Stands::Since(0) => "Not known".to_owned(),
            Stands::Since(at) => {
                let day = day(at, now, offset);
                match day.as_str() {
                    "Today" | "Yesterday" => format!("Connected {}", day.to_lowercase()),
                    _ if WEEKDAYS.contains(&day.as_str()) => format!("Connected on {day}"),
                    _ => format!("Connected {day}"),
                }
            }
        }
    }

    /// As a sentence has it: "this Mac", or its name.
    pub fn place(&self) -> &str {
        if self.id == Id::Here { this() } else { &self.name }
    }

    /// The same at the head of a sentence.
    fn head(&self) -> &str {
        if self.id == Id::Here { this_one() } else { &self.name }
    }
}

impl Picture {
    pub fn device(&self, id: &Id) -> Option<&Device> {
        self.devices.iter().find(|device| &device.id == id)
    }

    /// The upper row: this computer first, the others as they were added.
    pub fn computers(&self) -> impl Iterator<Item = &Device> + Clone {
        self.devices.iter().filter(|device| !device.kind.held())
    }

    /// The lower row: phones and tablets.
    pub fn phones(&self) -> impl Iterator<Item = &Device> + Clone {
        self.devices.iter().filter(|device| device.kind.held())
    }

    pub fn line(&self, one: &Id, other: &Id) -> Option<&Line> {
        self.lines.iter().find(|line| line.joins(one, other))
    }

    /// Those that a device is connected with, in the order of the map.
    pub fn with(&self, id: &Id) -> Vec<&Device> {
        self.devices.iter().filter(|device| self.line(id, &device.id).is_some_and(Line::connected)).collect()
    }

    /// Those that a device could be connected with and is not: a computer
    /// that a person disconnected, a phone and the computers it has not.
    pub fn could(&self, id: &Id) -> Vec<&Device> {
        let Some(device) = self.device(id) else { return Vec::new() };
        self.devices.iter().filter(|other| fits(device, other) && !self.line(id, &other.id).is_some_and(Line::connected)).collect()
    }

    /// Everything that is not connected and could be: what **Connect
    /// Everything** does.
    pub fn missing(&self) -> Vec<[&Id; 2]> {
        let mut missing = Vec::new();
        for (at, one) in self.devices.iter().enumerate() {
            for other in &self.devices[at + 1..] {
                if fits(one, other) && !self.line(&one.id, &other.id).is_some_and(Line::connected) {
                    missing.push([&one.id, &other.id]);
                }
            }
        }
        missing
    }

    /// What the map's bar says of what is chosen.
    pub fn says(&self, chosen: Chosen<'_>) -> String {
        match chosen {
            Chosen::Nothing => self.whole(),
            Chosen::Device(id) => self.device(id).map_or_else(|| self.whole(), |device| self.one(device)),
            Chosen::Line(one, other) => self.line(one, other).map_or_else(|| self.whole(), |line| self.between(line)),
        }
    }

    fn whole(&self) -> String {
        if let Some(why) = &self.unread {
            return why.clone();
        }
        let computers = self.computers().count();
        // A phone with an older app takes no other computer: it lacks none.
        let lacks = |phone: &&Device| !phone.older && self.has(phone) < computers;
        let lacking: Vec<&str> = self.phones().filter(lacks).map(|phone| phone.name.as_str()).collect();
        let off: Vec<&str> = self.computers().filter(|computer| computer.stands == Stands::Off).map(|computer| computer.name.as_str()).collect();
        // One that is being connected for the first time has no reason yet.
        let waits = |made: bool| -> Vec<&str> {
            self.computers().filter(|computer| computer.stands == Stands::Away && computer.why.is_empty() == made).map(|computer| computer.name.as_str()).collect()
        };
        let (away, made) = (waits(false), waits(true));
        match (lacking.as_slice(), off.as_slice()) {
            ([_], _) => return self.phones().find(lacks).map(|phone| self.one(phone)).unwrap_or_default(),
            ([one, other], _) => return format!("{one} and {other} do not have all {computers} computers."),
            ([_, ..], _) => return format!("{} phones do not have all {computers} computers.", lacking.len()),
            ([], [one]) => return format!("{one} is not connected."),
            ([], [_, ..]) => return format!("{} are not connected.", some(&off)),
            ([], []) => {}
        }
        let phones = self.phones().count();
        let counted = |n: usize, what: &str| if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") };
        let all = match (computers, phones) {
            (..=1, 0) => return "No phone and no other computer is connected yet.".to_owned(),
            (..=1, 1) => return self.phones().next().map(|phone| self.one(phone)).unwrap_or_default(),
            (..=1, _) => return format!("{phones} phones are connected with {}.", this()),
            (_, 0) => counted(computers, "computer"),
            _ => format!("{} and {}", counted(computers, "computer"), counted(phones, "phone")),
        };
        match (away.as_slice(), made.as_slice()) {
            ([], []) => format!("{all}, all connected."),
            ([], _) => format!("{all}. {} connects with {}…", this_one(), some(&made)),
            ([one], _) => {
                let why = self.computers().find(|computer| computer.name == **one).map_or("", |computer| computer.why.as_str());
                format!("{all}. {why}")
            }
            _ => format!("{all}. {} do not answer now.", some(&away)),
        }
    }

    /// How many of the computers a phone has, this one among them.
    fn has(&self, phone: &Device) -> usize {
        self.with(&phone.id).iter().filter(|device| !device.kind.held()).count()
    }

    fn one(&self, device: &Device) -> String {
        if device.kind.held() {
            let (has, all) = (self.has(device), self.computers().count());
            return match (device.older, all) {
                (_, ..=1) => format!("{} is connected with {}.", device.name, this()),
                (true, _) => format!("{} is connected with {}. Update Moonship on it to give it the others.", device.name, this()),
                (false, _) if has >= all => format!("{} has all {all} computers.", device.name),
                (false, _) => format!("{} has {has} of {all} computers.", device.name),
            };
        }
        let with = self.with(&device.id);
        let with: Vec<&str> = with.iter().map(|other| other.place()).collect();
        match (device.stands, with.is_empty()) {
            (Stands::Off, _) => format!("{} is not connected.", device.name),
            (_, true) => format!("{} is not connected with anything yet.", device.head()),
            _ => format!("{} is with {}.", device.head(), some(&with)),
        }
    }

    fn between(&self, line: &Line) -> String {
        let [Some(one), Some(other)] = line.ends.each_ref().map(|id| self.device(id)) else { return self.whole() };
        if let How::Asked(id) = line.how {
            let by = self.asks.iter().find(|ask| ask.id == id).map_or("An agent", |ask| ask.by.as_str());
            return format!("{by} asks to connect {} with {}.", one.place(), other.place());
        }
        match (&one.id, &other.id) {
            (Id::Phone(_), Id::Computer(_)) => format!("{} reaches {} through {}.", one.name, other.name, this()),
            _ if line.how == How::Making => format!("{} connects with {}…", one.head(), other.place()),
            // It is one of this computer's, and not reached now.
            _ if !other.why.is_empty() => other.why.clone(),
            _ => format!("{} is connected with {}.", one.head(), other.place()),
        }
    }

    /// What an agent asks for, as the question says it: "Connect iPhone 17
    /// Pro with studio, mac-mini and pc".
    pub fn asked(&self, ask: &Ask) -> String {
        let named = |ids: &[Id]| ids.iter().filter_map(|id| self.device(id)).map(Device::place).collect::<Vec<_>>();
        let phone = self.device(&ask.phone).map_or("the phone", |phone| phone.name.as_str());
        sentence(phone, &named(&ask.adds), &named(&ask.leaves), ask.all)
    }

    /// What `moonship network --json` writes: names and nothing that only
    /// Moonship uses, as every name stands for one device alone.
    pub fn json(&self) -> J {
        let name = |id: &Id| J::from(self.device(id).map_or("", |device| device.name.as_str()));
        let names = |ids: &[Id]| J::Arr(ids.iter().map(name).collect());
        let computer = |device: &Device| {
            let state = match device.stands {
                Stands::Here => "here",
                Stands::Online => "online",
                Stands::Off => "off",
                _ => "away",
            };
            J::obj().with("name", device.name.as_str()).with("kind", device.kind.word()).with("state", state).with("why", device.why.as_str()).with("system", device.system.as_str()).with("moonship", device.moonship.as_str())
        };
        let phone = |device: &Device| {
            let told = J::obj().with("name", device.name.as_str()).with("kind", device.kind.word()).with("here", device.stands == Stands::Present);
            let told = match device.stands {
                Stands::Seen(at) => told.with("seen", at),
                Stands::Since(at) => told.with("since", at),
                _ => told,
            };
            told.with("system", device.system.as_str()).with("moonship", device.moonship.as_str()).with("all", device.all).with("older", device.older)
        };
        let line = |line: &Line| {
            let state = match line.how {
                How::InUse => "in use",
                How::Idle => "connected",
                How::Making => "connecting",
                How::Asked(_) => "asked",
            };
            J::obj().with("from", name(&line.ends[0])).with("to", name(&line.ends[1])).with("state", state)
        };
        let ask = |ask: &Ask| {
            J::obj().with("id", ask.id).with("by", ask.by.as_str()).with("project", ask.project.as_str()).with("phone", name(&ask.phone)).with("adds", names(&ask.adds)).with("leaves", names(&ask.leaves)).with("all", ask.all)
        };
        let told = J::obj()
            .with("version", 1_u64)
            .with("revision", self.revision)
            .with("computers", self.computers().map(computer).collect::<Vec<_>>())
            .with("phones", self.phones().map(phone).collect::<Vec<_>>())
            .with("lines", self.lines.iter().map(line).collect::<Vec<_>>())
            .with("asks", self.asks.iter().map(ask).collect::<Vec<_>>());
        match &self.unread {
            Some(why) => told.with("unread", why.as_str()),
            None => told,
        }
    }
}

/// Whether these two can be connected at all: this computer with every
/// other, a phone with every computer. Two others have no line of their own
/// here, nor have two phones, nor a phone whose app knows nothing of it.
fn fits(one: &Device, other: &Device) -> bool {
    match (&one.id, &other.id) {
        (Id::Here, Id::Computer(_)) | (Id::Computer(_), Id::Here) | (Id::Here, Id::Phone(_)) | (Id::Phone(_), Id::Here) => true,
        (Id::Phone(_), Id::Computer(_)) => !one.older,
        (Id::Computer(_), Id::Phone(_)) => !other.older,
        _ => false,
    }
}

/// A change of what a phone has, in one sentence with no full stop.
pub fn sentence(phone: &str, adds: &[&str], leaves: &[&str], all: bool) -> String {
    let with = if all { "all computers".to_owned() } else { joined(adds) };
    match (all || !adds.is_empty(), leaves.is_empty()) {
        (true, true) if all && !adds.is_empty() => format!("Connect {phone} with all computers: {}", joined(adds)),
        (true, true) => format!("Connect {phone} with {with}"),
        (true, false) => format!("Connect {phone} with {with}, and disconnect it from {}", joined(leaves)),
        (false, _) => format!("Disconnect {phone} from {}", joined(leaves)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: Id, name: &str, kind: Kind, stands: Stands) -> Device {
        Device { id, former: None, name: name.into(), kind, stands, why: String::new(), system: String::new(), moonship: String::new(), all: false, older: false, ssh: false }
    }

    fn computer(name: &str, stands: Stands) -> Device {
        device(Id::Computer(name.into()), name, Kind::Desktop, stands)
    }

    fn phone(id: &str, name: &str) -> Device {
        device(Id::Phone(id.into()), name, Kind::Phone, Stands::Present)
    }

    fn line(one: &Id, other: &Id, how: How) -> Line {
        Line { ends: [one.clone(), other.clone()], how }
    }

    /// This computer, `studio` and `pc`, both online, and an iPhone that has
    /// this one and studio.
    fn three_and_a_phone() -> Picture {
        let phone = phone("a", "iPhone 17 Pro");
        let (studio, pc) = (computer("studio", Stands::Online), computer("pc", Stands::Online));
        let lines = vec![
            line(&Id::Here, &studio.id, How::InUse),
            line(&Id::Here, &pc.id, How::InUse),
            line(&phone.id, &Id::Here, How::InUse),
            line(&phone.id, &studio.id, How::Idle),
        ];
        Picture { revision: 41, devices: vec![device(Id::Here, "MacBook Pro", Kind::Laptop, Stands::Here), studio, pc, phone], lines, ..Picture::default() }
    }

    #[test]
    fn the_bar_says_what_is_missing_and_what_is_chosen() {
        let mut picture = three_and_a_phone();
        let (studio, pc, phone) = (picture.devices[1].id.clone(), picture.devices[2].id.clone(), picture.devices[3].id.clone());
        assert_eq!(picture.says(Chosen::Nothing), "iPhone 17 Pro has 2 of 3 computers.");
        assert_eq!(picture.says(Chosen::Device(&phone)), "iPhone 17 Pro has 2 of 3 computers.");
        assert_eq!(picture.says(Chosen::Device(&studio)), format!("studio is with {} and iPhone 17 Pro.", this()));
        assert_eq!(picture.says(Chosen::Device(&pc)), format!("pc is with {}.", this()));
        assert_eq!(picture.says(Chosen::Device(&Id::Here)), format!("{} is with studio, pc and iPhone 17 Pro.", this_one()));
        assert_eq!(picture.says(Chosen::Line(&studio, &phone)), format!("iPhone 17 Pro reaches studio through {}.", this()));
        assert_eq!(picture.says(Chosen::Line(&phone, &Id::Here)), format!("iPhone 17 Pro is connected with {}.", this()));
        assert_eq!(picture.says(Chosen::Line(&Id::Here, &pc)), format!("{} is connected with pc.", this_one()));

        picture.lines.push(line(&phone, &pc, How::Idle));
        assert_eq!(picture.says(Chosen::Nothing), "3 computers and 1 phone, all connected.");
        assert_eq!(picture.says(Chosen::Device(&phone)), "iPhone 17 Pro has all 3 computers.");
        picture.devices[1].stands = Stands::Away;
        assert_eq!(picture.says(Chosen::Nothing), format!("3 computers and 1 phone. {} connects with studio…", this_one()));
        // It belongs to this computer also while it is away.
        (picture.devices[1].why, picture.lines[0].how) = ("studio does not let MacBook Pro in any more.".into(), How::Idle);
        assert_eq!(picture.says(Chosen::Nothing), "3 computers and 1 phone. studio does not let MacBook Pro in any more.");
        assert_eq!(picture.says(Chosen::Line(&Id::Here, &studio)), "studio does not let MacBook Pro in any more.");
        assert_eq!(picture.says(Chosen::Device(&studio)), format!("studio is with {} and iPhone 17 Pro.", this()));
        picture.devices[1].stands = Stands::Off;
        assert_eq!(picture.says(Chosen::Nothing), "studio is not connected.");
        assert_eq!(picture.says(Chosen::Device(&studio)), "studio is not connected.");
        // What could not be read is said before all else: a map that shows
        // no phone would say that there is none.
        picture.unread = Some("What this Mac knows of its phones could not be read.".into());
        assert_eq!(picture.says(Chosen::Nothing), "What this Mac knows of its phones could not be read.");
    }

    #[test]
    fn several_phones_that_lack_a_computer_are_said_together() {
        let mut picture = three_and_a_phone();
        let second = phone("b", "Pixel 10");
        picture.lines.push(line(&second.id, &Id::Here, How::Idle));
        picture.devices.push(second);
        assert_eq!(picture.says(Chosen::Nothing), "iPhone 17 Pro and Pixel 10 do not have all 3 computers.");
        let third = phone("c", "iPad");
        picture.lines.push(line(&third.id, &Id::Here, How::Idle));
        picture.devices.push(third);
        assert_eq!(picture.says(Chosen::Nothing), "3 phones do not have all 3 computers.");
    }

    #[test]
    fn one_computer_alone_says_what_it_has() {
        let mut picture = Picture { devices: vec![device(Id::Here, "MacBook Pro", Kind::Laptop, Stands::Here)], ..Picture::default() };
        assert_eq!(picture.says(Chosen::Nothing), "No phone and no other computer is connected yet.");
        assert_eq!(picture.says(Chosen::Device(&Id::Here)), format!("{} is not connected with anything yet.", this_one()));
        let first = phone("a", "iPhone 17 Pro");
        picture.lines.push(line(&first.id, &Id::Here, How::InUse));
        picture.devices.push(first);
        assert_eq!(picture.says(Chosen::Nothing), format!("iPhone 17 Pro is connected with {}.", this()));
        let second = phone("b", "Pixel 10");
        picture.lines.push(line(&second.id, &Id::Here, How::Idle));
        picture.devices.push(second);
        assert_eq!(picture.says(Chosen::Nothing), format!("2 phones are connected with {}.", this()));
    }

    #[test]
    fn a_phone_can_have_every_computer_and_two_others_have_no_line_here() {
        let mut picture = three_and_a_phone();
        let names = |devices: Vec<&Device>| devices.iter().map(|device| device.name.clone()).collect::<Vec<_>>();
        let (studio, phone) = (picture.devices[1].id.clone(), picture.devices[3].id.clone());
        assert_eq!(names(picture.could(&phone)), ["pc"]);
        assert_eq!(names(picture.with(&phone)), ["MacBook Pro", "studio"]);
        assert!(picture.could(&studio).is_empty());
        let pc = picture.devices[2].id.clone();
        assert_eq!(picture.missing(), [[&pc, &phone]]);
        // An asked line is none yet.
        picture.lines.push(line(&phone, &pc, How::Asked(7)));
        assert_eq!(names(picture.could(&phone)), ["pc"]);
        assert_eq!(picture.missing().len(), 1);
        // A phone with an older app has this computer and lacks nothing.
        picture.lines.pop();
        picture.devices[3].older = true;
        assert!(picture.could(&phone).is_empty() && picture.missing().is_empty());
        assert!(picture.says(Chosen::Device(&phone)).ends_with("Update Moonship on it to give it the others."));
        assert_eq!(picture.says(Chosen::Nothing), "3 computers and 1 phone, all connected.");
    }

    #[test]
    fn a_question_says_what_would_change() {
        let mut picture = three_and_a_phone();
        let (studio, pc, phone) = (picture.devices[1].id.clone(), picture.devices[2].id.clone(), picture.devices[3].id.clone());
        let mut ask = Ask { id: 7, by: "Claude Code".into(), project: "moonship".into(), phone: phone.clone(), adds: vec![studio.clone(), pc.clone()], leaves: vec![], all: false, until: 0 };
        assert_eq!(picture.asked(&ask), "Connect iPhone 17 Pro with studio and pc");
        ask.all = true;
        assert_eq!(picture.asked(&ask), "Connect iPhone 17 Pro with all computers: studio and pc");
        ask.adds.clear();
        assert_eq!(picture.asked(&ask), "Connect iPhone 17 Pro with all computers");
        (ask.all, ask.leaves) = (false, vec![studio]);
        assert_eq!(picture.asked(&ask), "Disconnect iPhone 17 Pro from studio");
        ask.adds = vec![pc.clone()];
        assert_eq!(picture.asked(&ask), "Connect iPhone 17 Pro with pc, and disconnect it from studio");
        picture.asks.push(ask);
        picture.lines.push(line(&phone, &pc, How::Asked(7)));
        assert_eq!(picture.says(Chosen::Line(&phone, &pc)), "Claude Code asks to connect iPhone 17 Pro with pc.");
    }

    #[test]
    fn a_day_is_told_as_a_person_counts_back() {
        // 25 December 2026, 19:30 at Greenwich, a Friday.
        const NOW: u64 = 1_798_227_000;
        const DAY: u64 = 86_400;
        let quiet = |stands, offset| Device { stands, ..phone("a", "iPhone") }.quiet(NOW, offset);
        assert_eq!(quiet(Stands::Present, 0), "Online");
        assert_eq!(quiet(Stands::Seen(NOW - 60), 0), "Today");
        assert_eq!(quiet(Stands::Seen(NOW + 60), 0), "Today");
        assert_eq!(quiet(Stands::Seen(NOW - DAY), 0), "Yesterday");
        assert_eq!(quiet(Stands::Seen(NOW - 4 * DAY), 0), "Monday");
        assert_eq!(quiet(Stands::Seen(NOW - 22 * DAY), 0), "3 December");
        assert_eq!(quiet(Stands::Seen(NOW - 365 * DAY), 0), "25 December 2025");
        // Five hours to the east Saturday began half an hour ago.
        assert_eq!(quiet(Stands::Seen(NOW - 15 * 60), 5 * 3600), "Today");
        assert_eq!(quiet(Stands::Seen(NOW - 60 * 60), 5 * 3600), "Yesterday");
        assert_eq!(quiet(Stands::Since(NOW), 0), "Connected today");
        assert_eq!(quiet(Stands::Since(NOW - 4 * DAY), 0), "Connected on Monday");
        assert_eq!(quiet(Stands::Since(NOW - 22 * DAY), 0), "Connected 3 December");
    }

    #[test]
    fn many_names_are_cut_and_a_few_are_not() {
        assert_eq!(joined(&["studio", "mac-mini", "pc"]), "studio, mac-mini and pc");
        assert_eq!(some(&["a", "b", "c", "d"]), "a, b, c and d");
        assert_eq!(some(&["a", "b", "c", "d", "e"]), "a, b, c and 2 more");
    }

    #[test]
    fn what_an_agent_reads_names_devices_and_nothing_only_moonship_uses() {
        let mut picture = three_and_a_phone();
        picture.devices[3].id = Id::Phone("00112233445566778899aabbccddeeff".into());
        for line in &mut picture.lines {
            for end in &mut line.ends {
                if let Id::Phone(id) = end {
                    *id = "00112233445566778899aabbccddeeff".into();
                }
            }
        }
        let text = picture.json().text();
        assert!(!text.contains("00112233"), "{text}");
        let told = J::parse(&text).unwrap();
        assert_eq!(told.arr("computers")[0].str("state"), Some("here"));
        assert_eq!(told.arr("phones")[0].get("here"), Some(&J::Bool(true)));
        let line = &told.arr("lines")[3];
        assert_eq!((line.str("from"), line.str("to"), line.str("state")), (Some("iPhone 17 Pro"), Some("studio"), Some("connected")));
    }
}
