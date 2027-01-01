//! For the tests that tell the window what nobody thinks of: dice, odd words,
//! and rounds with other dice each for a few seconds. A run begins with dice
//! of its own and prints them: `DICE=N` plays that one round again and tells
//! what the window was told in it, and `DICE_SECONDS=N` plays for longer.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant, SystemTime};

/// The first `most` bytes of a text, or less, by whole letters.
pub fn cut(text: &str, most: usize) -> String {
    text[..text.floor_char_boundary(most)].to_owned()
}

pub struct Dice(u64);

impl Dice {
    pub fn of(number: u64) -> Dice {
        Dice(number.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x2545_f491_4f6c_dd1d | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() >> 11) as usize % n.max(1)
    }

    pub fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    pub fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }

    /// A word, a name, a path or a line as people and programs write them,
    /// and as nobody does.
    pub fn word(&mut self) -> String {
        const WORDS: &[&str] = &[
            "", " ", "a", "main", "orbit", "Fix the scroll of the list", "\u{0}", "\n", "\t", "\r\n", "\u{200f}שלום", "مرحبا بالعالم", "👩\u{200d}👩\u{200d}👧\u{200d}👦",
            "🇹🇷🇹", "e\u{301}\u{301}\u{301}", "\u{301}", "İstanbul’da ışık", "ß", "ﬁ", "\u{feff}", "\u{202e}abc", "日本語のタイトル", "/", "~", "~/orbit", "/srv/logs", "guest@studio:~/orbit",
            "/code/orbit", "/code/orbit/", "orbit/", "/code/.trees/skip", "#31", "#", "ms/fix-31", "…", "\u{1b}[31m", "%", "{}", "claude", "codex", "claude-code", "pi", "agy", "opencode", "idle", "working", "blocked", "done", "error",
            "permission", "question", "auth", "Allow edit?", "feature/one/two", "GH-12", "12", "-1", "1e9", "http://localhost:3000", "✳ Fix it", "⠂ Working", "·", "—", "a\u{a0}b", "\u{2028}", "\u{10ffff}", "ａｂｃ", "ẞ", "Ǆ", "K",
        ];
        match self.below(40) {
            // No title is longer.
            0 => cut(&self.pick(WORDS).repeat(self.below(900)), vt::TITLE_MAX),
            1..=8 => format!("{}{}", self.pick(WORDS), self.pick(WORDS)),
            9..=12 => format!("{} {} {}", self.pick(WORDS), self.pick(WORDS), self.pick(WORDS)),
            13 => (0..self.below(12)).map(|_| char::from_u32(self.below(0x11_0000) as u32).unwrap_or('x')).collect(),
            _ => (*self.pick(WORDS)).to_owned(),
        }
    }

    pub fn words(&mut self, most: usize) -> Vec<String> {
        (0..self.below(most + 1)).map(|_| self.word()).collect()
    }

    /// A Terminal's number: few of them, so that they meet.
    pub fn id(&mut self) -> u32 {
        match self.below(30) {
            0 => 0,
            1 => u32::MAX,
            2 => u32::MAX - 1,
            3 => 1 << 31,
            _ => 1 + self.below(12) as u32,
        }
    }

    /// A number nobody thinks of, now and then, and else a small one.
    pub fn number(&mut self) -> u64 {
        match self.below(12) {
            0 => 0,
            1 => u64::MAX,
            2 => u64::MAX / 2,
            3 => 1 << 53,
            4 => u64::from(u32::MAX),
            5 => i64::MAX as u64 + 1,
            6 => 1_798_800_000,
            7 => 1_798_800_000_000,
            _ => self.below(100) as u64,
        }
    }
}

thread_local! {
    /// Whether this thread plays: where it falls is noted then, and not told
    /// on stderr each time.
    static PLAYS: Cell<bool> = const { Cell::new(false) };
    static FELL: RefCell<String> = const { RefCell::new(String::new()) };
    static REACHED: RefCell<BTreeMap<&'static str, u64>> = const { RefCell::new(BTreeMap::new()) };
}

/// Whether what this thread is told is made up by dice.
pub fn playing() -> bool {
    PLAYS.get()
}

/// How often something was reached, for a run that fell nowhere to show that
/// it was where it should have been.
pub fn reached(what: &'static str, times: usize) {
    REACHED.with_borrow_mut(|reached| *reached.entry(what).or_default() += times as u64);
}

/// Tells what the window is told, where one round is played again.
pub fn tells(what: impl FnOnce() -> String) {
    if std::env::var_os("DICE").is_some() {
        println!("{}", what());
    }
}

/// Of a thread that plays, the place where it falls, what is said there and
/// the functions of the App that led to it. All others go on as they did.
fn notes_where_it_falls() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let others = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !PLAYS.get() {
                return others(info);
            }
            let place = info.location().map(|at| format!("{}:{}", at.file(), at.line())).unwrap_or_default();
            let says = info.payload().downcast_ref::<String>().cloned().or_else(|| info.payload().downcast_ref::<&str>().map(|says| (*says).to_owned())).unwrap_or_default();
            let way = std::backtrace::Backtrace::force_capture().to_string();
            let way = way.lines().map(str::trim).filter(|line| line.contains("moonship::") && !line.contains("::dice::") && !line.contains("::odd::")).filter_map(|line| line.split_once(": ").map(|(_, name)| name));
            FELL.set(format!("{place} {}\n      {}", cut(&says.replace('\n', " "), 300), way.take(6).collect::<Vec<_>>().join("\n      ")));
        }));
    });
}

/// Plays `round` for three seconds, with other dice each time, and fails with
/// every place where the App would have ended, and the dice that led there.
/// `has` is what some round has to have reached for this to show anything: on
/// a computer with much else to do it plays on until one has.
pub fn plays(what: &str, has: &[&str], round: impl Fn(&mut Dice) + Sync) {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    let (only, lasts) = (number("DICE"), Duration::from_secs(number("DICE_SECONDS").unwrap_or(3)));
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |now| now.as_micros() as u64 % 1_000_000_000);
    let (first, began) = (only.unwrap_or(now), Instant::now());
    notes_where_it_falls();
    let (next, over) = (AtomicU64::new(first), AtomicBool::new(false));
    let (fell, reached) = (Mutex::new(BTreeMap::<String, (u64, u64)>::new()), Mutex::new(BTreeMap::<&str, u64>::new()));
    // What each plays, and since when: a round that does not end is a window
    // that hangs, and the run is ended from outside then.
    let stands: Vec<Mutex<Option<(u64, Instant)>>> = (0..if only.is_some() { 1 } else { 2 }).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        let players: Vec<_> = stands
            .iter()
            .map(|stands| {
                let (fell, reached, next, round) = (&fell, &reached, &next, &round);
                let plays = move || {
                    PLAYS.set(true);
                    let enough = || {
                        let (long, all) = (began.elapsed(), reached.lock().unwrap());
                        long > lasts * 10 || long > lasts && has.iter().all(|what| all.get(what).is_some_and(|times| *times > 0))
                    };
                    loop {
                        let dice = next.fetch_add(1, Ordering::Relaxed);
                        if only.map_or_else(enough, |only| dice != only) {
                            break;
                        }
                        *stands.lock().unwrap() = Some((dice, Instant::now()));
                        if catch_unwind(AssertUnwindSafe(|| round(&mut Dice::of(dice)))).is_err() {
                            // One place by where it is and who led there, and not by
                            // what it says of this time.
                            let (place, at) = (|at: &str| (at.split(' ').next().unwrap_or_default().to_owned(), at.lines().nth(1).unwrap_or_default().to_owned()), FELL.take());
                            let mut fell = fell.lock().unwrap();
                            match fell.iter_mut().find(|(has, _)| place(has) == place(&at)) {
                                Some((_, (_, times))) => *times += 1,
                                None => drop(fell.insert(at, (dice, 1))),
                            }
                        }
                        *stands.lock().unwrap() = None;
                        let mut all = reached.lock().unwrap();
                        REACHED.take().into_iter().for_each(|(what, times)| *all.entry(what).or_default() += times);
                    }
                };
                std::thread::Builder::new().stack_size(8 << 20).spawn_scoped(scope, plays).unwrap()
            })
            .collect();
        scope.spawn(|| {
            let mut said = Vec::new();
            while !over.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                for (dice, since) in stands.iter().filter_map(|stands| *stands.lock().unwrap()) {
                    if since.elapsed() > Duration::from_secs(60) && !said.contains(&dice) {
                        said.push(dice);
                        // Past what a test catches of its output, as it may
                        // never come to its end.
                        let _ = writeln!(std::io::stderr(), "{what}: no end after 60 s with DICE={dice}");
                    }
                }
            }
        });
        players.into_iter().for_each(|player| player.join().unwrap());
        over.store(true, Ordering::Relaxed);
    });
    let (fell, reached) = (fell.into_inner().unwrap(), reached.into_inner().unwrap());
    println!("{what}: {} rounds from DICE={first} on in {:?}, reached {reached:?}", next.into_inner() - first, began.elapsed());
    let said: Vec<String> = fell.iter().map(|(at, (dice, times))| format!("  {times} times, first with DICE={dice}: {at}")).collect();
    assert!(fell.is_empty(), "{what}: the App would have ended at {} places:\n{}", fell.len(), said.join("\n"));
    let missed: Vec<&&str> = has.iter().filter(|what| reached.get(**what).is_none_or(|times| *times == 0)).collect();
    assert!(only.is_some() || missed.is_empty(), "{what}: no round came to {missed:?}, which shows nothing of it");
}
