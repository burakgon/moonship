//! The Core's side of the alerts to phones (`alerts.rs`): what it knows of
//! a notification as one is about to go out, the phones' requests, and the
//! sending, each in a thread of its own that runs `curl`, so that nothing
//! of the relay or of a network is ever waited for in the Core's loop.

use crate::network::records::{Record, Records};
use super::*;
use crate::alerts::relay::{self, Answer};
use crate::alerts::sealed::{News, What};
use crate::alerts::{Alerts, File, Job, Now, of};
use crate::notifications::{Kind, Notice};
use crate::rows::Row;
use std::cell::OnceCell;
use std::sync::mpsc::{self, Receiver, Sender};

/// The timer that wakes the Core for what waits to go out.
pub(super) const TIMER: usize = (1 << 39) + 5;

/// How long a phone waits at most to hear how its test went.
const TEST: Duration = Duration::from_secs(20);

/// How long after the file could not be read or written it is tried again.
const AGAIN: Duration = Duration::from_secs(15);

/// The phones, and what is on its way to them.
pub(super) struct Phones {
    alerts: Alerts,
    file: File,
    /// Why the file could not be read, until it could: nobody knows which
    /// phones there are then.
    unread: Option<String>,
    /// What the log says of the file, until it is read and written again.
    said: String,
    /// The notifications posted since the turn began, by their numbers.
    posted: Vec<u64>,
    /// Looked at as the turn ends, also where nothing else moved.
    due: bool,
    /// The clients that asked for a test, each with its phone and until
    /// when they wait.
    tests: Vec<(RawFd, String, Instant)>,
    tell: Sender<(String, u64, Answer)>,
    heard: Receiver<(String, u64, Answer)>,
    /// What the Core watches to hear of an answer, and the other end.
    wake: Option<(UnixStream, UnixStream)>,
}

impl Phones {
    pub(super) fn new() -> Phones {
        let (tell, heard) = mpsc::channel();
        let wake = UnixStream::pair().ok().filter(|(ours, theirs)| ours.set_nonblocking(true).and(theirs.set_nonblocking(true)).is_ok());
        Phones { alerts: Alerts::default(), file: File::default(), unread: None, said: String::new(), posted: Vec::new(), due: true, tests: Vec::new(), tell, heard, wake }
    }

    /// Takes in what was kept, for the Keeper `owner` names.
    pub(super) fn load(&mut self, owner: restore::Owner) {
        let Some(path) = Alerts::path() else { return };
        match Alerts::load(&path, owner) {
            Ok(alerts) => (self.alerts, self.unread) = (alerts, None),
            Err(why) => {
                self.says(format!("{} cannot be read: {why}", path.display()));
                self.unread = Some(why);
            }
        }
    }

    /// Writes into the log what is wrong with the file, once.
    fn says(&mut self, what: String) {
        if self.said != what {
            eprintln!("moonship: {what}");
            self.said = what;
        }
    }

    /// Whether there is nobody to tell.
    fn none(&self) -> bool {
        self.alerts.none() && self.unread.is_none()
    }

    pub(super) fn fd(&self) -> Option<RawFd> {
        self.wake.as_ref().map(|(ours, _)| ours.as_raw_fd())
    }

    /// A notification was posted: whom it goes to is seen as the turn ends.
    pub(super) fn posted(&mut self, number: u64) {
        if !self.none() {
            self.posted.push(number);
        }
    }

    pub(super) fn wakes(&mut self) {
        self.due = true;
    }

    /// Whether a client waits to hear how its test went.
    pub(super) fn waits(&self, client: RawFd) -> bool {
        self.tests.iter().any(|(waits, ..)| *waits == client)
    }

    pub(super) fn drop_client(&mut self, client: RawFd) {
        self.tests.retain(|(waits, ..)| *waits != client);
    }

    /// Takes in what the relay answered.
    fn hear(&mut self, now: u64) {
        if let Some((ours, _)) = &mut self.wake {
            while matches!(ours.read(&mut [0; 64]), Ok(1..)) {}
        }
        while let Ok((phone, serial, answer)) = self.heard.try_recv() {
            self.alerts.came((&phone, serial), &answer, now);
        }
    }

    fn send(&self, job: Job) {
        let tell = self.tell.clone();
        let wake = self.wake.as_ref().and_then(|(_, theirs)| theirs.try_clone().ok());
        let (phone, serial) = (job.phone.clone(), job.serial);
        let go = move || {
            let relay = job.relay.clone();
            let _ = tell.send((job.phone.clone(), job.serial, relay::send(&relay, &job.body())));
            if let Some(mut wake) = wake {
                let _ = wake.write(&[1]);
            }
        };
        if std::thread::Builder::new().name("alert".into()).spawn(go).is_err() {
            self.unsent((phone, serial), "no thread");
        }
    }

    /// One that could not leave: as with a relay that did not answer, it is
    /// tried again.
    fn unsent(&self, (phone, serial): (String, u64), why: &str) {
        let _ = self.tell.send((phone, serial, Answer::None(why.into())));
        if let Some((_, theirs)) = &self.wake {
            let _ = (&*theirs).write(&[1]);
        }
    }

    /// Writes what changed: at once, as a box may only leave once its count
    /// is kept, and a phone's key only be kept once it is asked for.
    fn keep(&mut self, owner: restore::Owner) -> Result<(), String> {
        let Some(path) = Alerts::path().filter(|_| self.alerts.take_changed()) else { return Ok(()) };
        let kept = self.file.keep(&path, &self.alerts, owner);
        match &kept {
            Ok(()) => self.said.clear(),
            Err(why) => {
                self.alerts.unkept();
                self.says(format!("{} cannot be written: {why}", path.display()));
            }
        }
        kept
    }
}

/// What this computer calls itself: the first part of its name.
fn computer() -> String {
    let name = sys::host_name().unwrap_or_default();
    name.split('.').next().filter(|name| !name.is_empty()).unwrap_or("this computer").to_owned()
}

/// Whether Direct's list of phones has the one whose certificate has this
/// mark: nothing where it cannot be read. None are paired where there is no
/// Direct, as on Linux.
fn paired(phones: &Option<Vec<crate::network::direct::Paired>>, mark: &[u8]) -> Option<bool> {
    phones.as_ref().map(|phones| phones.iter().any(|phone| phone.pin == mark))
}

fn direct() -> Option<Vec<crate::network::direct::Paired>> {
    crate::network::direct::folder().map_or(Some(Vec::new()), |folder| crate::network::direct::paired(&folder).ok())
}

/// Whether a phone that signs in over SSH is still one of this computer's:
/// nothing where that cannot be read. One that a person removed is not.
fn known(records: &Option<Vec<Record>>, device: &str) -> Option<bool> {
    records.as_ref().map(|records| records.iter().any(|record| record.removed.is_none() && record.goes_by(device)))
}

fn devices() -> Option<Vec<Record>> {
    Records::own().and_then(|records| records.all()).ok().filter(|kept| kept.unread.is_empty()).map(|kept| kept.phones)
}

/// Whether this computer has Direct: every Mac, and whatever has Direct's
/// folder. Elsewhere, as on Linux, the mark a phone says is nobody's.
fn has_direct() -> bool {
    cfg!(target_os = "macos") || crate::network::direct::folder().is_some_and(|folder| folder.is_dir())
}

/// The Core as one is about to go out.
struct World<'a> {
    core: &'a Core,
    quiet: bool,
    direct: OnceCell<Option<Vec<crate::network::direct::Paired>>>,
    devices: OnceCell<Option<Vec<Record>>>,
}

impl<'a> World<'a> {
    fn of(core: &'a Core, now: u64) -> World<'a> {
        World { core, quiet: quiet(now).is_some_and(|(_, on)| on), direct: OnceCell::new(), devices: OnceCell::new() }
    }

    /// What a phone is told of a notification.
    fn news(&self, notice: &Notice) -> News {
        let core = self.core;
        let facts = core.terminals.get(&notice.terminal).map(|t| facts(notice.terminal, t, &core.layout));
        // The agent, and what it waits for, where the title is Moonship's own
        // of it: a phone says that one in its own language.
        let agent = facts.as_ref().map(|facts| crate::conversations::title(facts.agent())).filter(|agent| !agent.is_empty() && notice.title.starts_with(agent)).unwrap_or_default();
        let why = facts.as_ref().filter(|_| notice.kind == Kind::Asks).map(|facts| facts.attention_kind()).filter(|why| matches!(*why, "permission" | "question" | "auth")).unwrap_or_default();
        News {
            number: notice.number,
            computer: self.computer(),
            kind: Some(notice.kind),
            why: why.to_owned(),
            agent: agent.to_owned(),
            row: notice.about.clone(),
            words: notice.body.clone(),
            terminal: notice.terminal,
            keeper: core.owner,
            workspace: notice.workspace.clone(),
            ..News::new(What::Notice, notice.at, notice.title.as_str())
        }
    }

    fn muted(&self, news: &News) -> bool {
        let rows = &self.core.list.rows;
        !news.workspace.is_empty() && rows.muted(&Row::Workspace(news.workspace.clone())) || news.terminal != 0 && rows.muted(&Row::Terminal(self.core.layout.tab_of(news.terminal)))
    }
}

impl Now for World<'_> {
    fn goes(&self, news: &mut News) -> bool {
        let Some(notice) = self.core.list.notices.get(news.number).filter(|notice| !notice.read) else { return false };
        if self.quiet || self.muted(news) {
            return false;
        }
        // What waits for its plan is said anew in place.
        news.words.clone_from(&notice.body);
        if news.kind == Some(Kind::Asks) {
            news.more = self.core.terminals.keys().filter(|&&id| id != news.terminal && self.asks(id)).count();
        }
        true
    }

    fn asks(&self, terminal: u32) -> bool {
        self.core.terminals.contains_key(&terminal) && matches!(self.core.layout.since_of(terminal), Some((Phase::Asks, _)))
    }

    fn quiet(&self) -> bool {
        self.quiet
    }

    fn paired(&self, mark: &[u8]) -> Option<bool> {
        paired(self.direct.get_or_init(direct), mark)
    }

    fn known(&self, device: &str) -> Option<bool> {
        known(self.devices.get_or_init(devices), device)
    }

    fn computer(&self) -> String {
        computer()
    }

    fn place(&self, workspace: &str) -> Option<crate::projects::Place> {
        self.core.projects.called(workspace)
    }
}

/// The quiet hours, where some are set, and whether they are on.
fn quiet(now: u64) -> Option<((u16, u16), bool)> {
    let rings = crate::settings::current().rings;
    let minute = ((now as i64 + sys::utc_offset(now)).rem_euclid(24 * 3600) / 60) as u16;
    rings.quiet.map(|hours| (hours, rings.quiet_at(minute)))
}

impl Core {
    /// Once a turn: gives what was posted to the phones that want it, sends
    /// what may go, and tells those that asked for a test how it went.
    pub(super) fn tend_alerts(&mut self) {
        let moved = self.layout_changed || !self.changed.is_empty() || !self.phones.posted.is_empty();
        if !std::mem::take(&mut self.phones.due) && (!moved || self.phones.none()) {
            return;
        }
        if self.phones.unread.is_some() {
            self.phones.load(self.owner);
            if self.phones.unread.is_some() {
                let _ = self.kq.after(TIMER, AGAIN);
                return;
            }
        }
        let posted = std::mem::take(&mut self.phones.posted);
        let now = seconds();
        self.phones.hear(now);
        let mut alerts = std::mem::take(&mut self.phones.alerts);
        let world = World::of(self, now);
        for notice in posted.into_iter().filter_map(|number| self.list.notices.get(number)) {
            let mut news = world.news(notice);
            if world.goes(&mut news) {
                alerts.post(&of(notice, self.owner), &news, now);
            }
        }
        alerts.tend(now, &world);
        let micros = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_micros() as u64);
        let jobs = alerts.next(now, micros, &world);
        self.phones.alerts = alerts;
        self.keeping.awaited(self.phones.alerts.awaited().filter(|until| *until > now));
        // Kept before anything leaves: a box's count is never used again,
        // also by a Core started anew. Where it cannot be kept, as on a full
        // disk, nothing leaves.
        let kept = self.phones.keep(self.owner).is_ok();
        for job in jobs {
            if kept {
                self.phones.send(job);
            } else {
                self.phones.unsent((job.phone, job.serial), "not kept");
            }
        }
        self.answer_tests(false);
        let wait = self.phones.alerts.wait(now).map(Duration::from_secs);
        let test = self.phones.tests.iter().map(|(_, _, until)| until.saturating_duration_since(Instant::now()) + Duration::from_millis(10)).min();
        if let Some(wait) = [wait, test, (!kept).then_some(AGAIN)].into_iter().flatten().min() {
            let _ = self.kq.after(TIMER, wait);
        }
    }

    /// Before another version of the Core takes this one's place: nobody
    /// tells those who wait for a test how it went after that.
    pub(super) fn hand_over_alerts(&mut self) {
        self.answer_tests(true);
        self.phones.alerts.hands_over();
        let _ = self.phones.keep(self.owner);
    }

    /// Tells those whose test had its answer, or who waited long enough,
    /// how the alerts are; or all of them.
    fn answer_tests(&mut self, all: bool) {
        let now = Instant::now();
        let (ready, waits) = std::mem::take(&mut self.phones.tests).into_iter().partition(|(_, phone, until)| all || now >= *until || !self.phones.alerts.tests(phone));
        self.phones.tests = waits;
        let ready: Vec<_> = ready;
        for (client, ..) in ready {
            let state = self.alerts_state();
            self.send(client, &state);
            self.serve_inbox(client);
        }
    }

    fn alerts_state(&self) -> Reply {
        let now = seconds();
        Reply::Text { text: self.phones.alerts.state(now, &computer(), crate::hearing::http::has_curl(), quiet(now)) }
    }

    /// Answers what a phone asks of its alerts here: always with how they
    /// are then; a test once the relay answered.
    pub(super) fn alerts_request(&mut self, client: RawFd, words: &[String]) -> Option<Reply> {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        if self.phones.unread.is_some() {
            self.phones.load(self.owner);
        }
        if let Some(why) = &self.phones.unread {
            return Some(Reply::Failed { reason: format!("This computer could not read which phones get its alerts: {why}.") });
        }
        let now = seconds();
        let direct = direct();
        let known = |mark: &[u8]| paired(&direct, mark);
        let devices = devices();
        let alerts = &mut self.phones.alerts;
        // What Direct has let go since is not said to be on.
        alerts.revoked(known, |device| self::known(&devices, device));
        let before = alerts.clone();
        let done = match words.as_slice() {
            ["alerts"] => Ok(()),
            ["alerts", "add", json] => alerts.add(json, has_direct(), known, now),
            ["alerts", "change", phone, json] => alerts.change(phone, json),
            ["alerts", "remove", phone] => {
                alerts.remove(phone);
                Ok(())
            }
            // By the window of this computer.
            ["alerts", "stop", phone] => {
                alerts.stop(phone, now);
                Ok(())
            }
            ["alerts", "test", phone] => match alerts.test(phone) {
                Ok(()) => {
                    self.phones.tests.push((client, (*phone).to_owned(), Instant::now() + TEST));
                    self.phones.due = true;
                    return None;
                }
                Err(reason) => Err(reason),
            },
            _ => Err("moonship list alerts | alerts add JSON | alerts change PHONE JSON | alerts remove PHONE | alerts stop PHONE | alerts test PHONE".into()),
        };
        self.phones.due = true;
        // A key that cannot be kept would be gone with this Core, and the
        // phone wait for alerts that never come: what is refused did not
        // take. How they are is said either way.
        let kept = if words.len() == 1 { Ok(()) } else { self.phones.keep(self.owner).map_err(|reason| format!("This computer could not keep the phone’s alerts: {reason}.")) };
        if kept.is_err() {
            self.phones.alerts = before;
            // It may have come as far as the file all the same.
            self.phones.alerts.unkept();
        }
        Some(done.and(kept).map_or_else(|reason| Reply::Failed { reason }, |()| self.alerts_state()))
    }

    /// A window says that somebody uses it, and hears whether that is of use
    /// to anyone: whether a phone is told what the agents here say.
    pub(super) fn used(&mut self) -> Reply {
        self.phones.alerts.used(seconds());
        Reply::Text { text: format!("{{\"done\":true,\"phones\":{}}}", !self.phones.none()) }
    }
}
