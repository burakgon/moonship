//! What agents ask a person to allow: that a phone gets other computers of
//! here, or loses some (ADR 0071).
//!
//! A question stands in a file of the runtime folder, where everybody who may
//! answer it reads it: the window, and each phone that is here. Whoever
//! answers first answers for all, and it is that answer which makes the
//! change; the command that asked only hears what became of it. So an answer
//! counts also where that command has ended meanwhile, as many agents end one
//! after a minute or two. The same question asked again is the one that
//! stands already, and goes on waiting.
//!
//! Nothing is allowed by silence: one that nobody answers is gone after ten
//! minutes. For as long after a No the same is not asked again.

use super::records;
use crate::chat::js::J;
use crate::runtime::Runtime;
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long a question stands, and how long an answer is remembered, in
/// seconds.
const STANDS: u64 = 600;

/// The most that stand at once, so that a program cannot bury a person.
const MOST: usize = 4;

/// The largest file that is read.
const LARGEST: u64 = 256 << 10;

/// How long one process waits for another that asks or answers. An answer
/// makes its change meanwhile.
const PATIENCE: Duration = Duration::from_secs(10);

/// How late a question may end.
const ENDS: Duration = Duration::from_secs(3);

/// What is told to whoever answers a question that is over: another was
/// first, or it ended with no answer.
pub const OVER: &str = "Nobody waits for this answer any more.";

/// What a phone would get and lose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wish {
    /// The phone, by its id.
    pub phone: String,
    /// Computers of here, by their names.
    pub adds: Vec<String>,
    pub leaves: Vec<String>,
    /// All of them, also one that is added later. `adds` has those that it
    /// lacks now.
    pub all: bool,
}

impl Wish {
    /// Whether it is the same to a person, in whatever order it was said.
    fn same(&self, other: &Self) -> bool {
        let sorted = |names: &[String]| {
            let mut names = names.to_vec();
            names.sort();
            names.dedup();
            names
        };
        self.phone == other.phone && self.all == other.all && sorted(&self.adds) == sorted(&other.adds) && sorted(&self.leaves) == sorted(&other.leaves)
    }

    /// Whether something of it was in `refused` too: a No to one computer is
    /// not got round by asking for two.
    fn shares(&self, refused: &Self) -> bool {
        let both = |ours: &[String], theirs: &[String]| ours.iter().any(|name| theirs.contains(name));
        let gets = |wish: &Self| wish.all || !wish.adds.is_empty();
        self.phone == refused.phone && ((refused.all || self.all) && gets(self) && gets(refused) || both(&self.adds, &refused.adds) || both(&self.leaves, &refused.leaves))
    }
}

/// What became of a question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A person allowed it, and it is done.
    Allowed,
    Refused,
    /// A person allowed it, and it could not be done: why, as a sentence.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// Another one for each, and higher than those before.
    pub id: u64,
    /// Who asks, as it is called: "Claude Code".
    pub by: String,
    /// The project it works in. Empty where that is not known.
    pub project: String,
    pub wish: Wish,
    /// When it is over, or forgotten once it was answered, in seconds since
    /// 1970.
    pub until: u64,
    /// None as long as it waits.
    pub outcome: Option<Outcome>,
}

impl Question {
    /// What is left of it to ask a person, of a phone and computers that are
    /// still here: none where nothing is.
    pub fn still(mut self, phone: impl Fn(&str) -> bool, computer: impl Fn(&str) -> bool) -> Option<Self> {
        self.wish.adds.retain(|name| computer(name));
        self.wish.leaves.retain(|name| computer(name));
        let something = self.wish.all || !self.wish.adds.is_empty() || !self.wish.leaves.is_empty();
        (something && phone(&self.wish.phone)).then_some(self)
    }

    fn json(&self) -> J {
        let names = |names: &[String]| J::Arr(names.iter().map(J::from).collect());
        let told = J::obj()
            .with("id", self.id)
            .with("by", &self.by)
            .with("project", &self.project)
            .with("phone", &self.wish.phone)
            .with("adds", names(&self.wish.adds))
            .with("leaves", names(&self.wish.leaves))
            .with("all", self.wish.all)
            .with("until", self.until);
        match &self.outcome {
            None => told,
            Some(Outcome::Allowed) => told.with("outcome", "allowed"),
            Some(Outcome::Refused) => told.with("outcome", "refused"),
            Some(Outcome::Failed(why)) => told.with("outcome", "failed").with("why", why),
        }
    }

    fn read(told: &J) -> Option<Self> {
        let number = |field: &str| told.num(field).filter(|n| *n >= 0. && n.fract() == 0.).map(|n| n as u64);
        let names = |field: &str| told.arr(field).iter().map(|name| name.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>();
        let word = |field: &str| told.str(field).unwrap_or_default().to_owned();
        let outcome = match told.str("outcome") {
            None => None,
            Some("allowed") => Some(Outcome::Allowed),
            Some("refused") => Some(Outcome::Refused),
            Some("failed") => Some(Outcome::Failed(word("why"))),
            Some(_) => return None,
        };
        let wish = Wish { phone: told.str("phone")?.to_owned(), adds: names("adds")?, leaves: names("leaves")?, all: told.flag("all") };
        Some(Self { id: number("id")?, by: word("by"), project: word("project"), wish, until: number("until")?, outcome })
    }
}

/// Those that wait, the oldest first.
fn open(all: &[Question], now: u64) -> impl Iterator<Item = &Question> {
    all.iter().filter(move |question| question.outcome.is_none() && question.until > now)
}

/// Asks, and says by which number: that of the same question where it stands
/// already. `at` is the clock in milliseconds.
fn asked(all: &mut Vec<Question>, by: &str, project: &str, wish: &Wish, at: u64) -> Result<u64, String> {
    let now = at / 1000;
    if let Some(question) = open(all, now).find(|question| question.wish.same(wish)) {
        return Ok(question.id);
    }
    if let Some(refused) = all.iter().find(|question| question.outcome == Some(Outcome::Refused) && question.until > now && wish.shares(&question.wish)) {
        let minutes = (refused.until - now).div_ceil(60);
        let after = if minutes == 1 { "a minute".to_owned() } else { format!("{minutes} minutes") };
        return Err(format!("A person said no to this. Do not ask for it again before {after} have passed, and then only if they want it."));
    }
    if open(all, now).count() >= MOST {
        return Err(format!("{MOST} questions wait for an answer already. Ask again when a person has answered them."));
    }
    let id = all.iter().map(|question| question.id + 1).max().unwrap_or(0).max(at);
    all.push(Question { id, by: by.to_owned(), project: project.to_owned(), wish: wish.clone(), until: now + STANDS, outcome: None });
    Ok(id)
}

/// Takes a person's answer, the first one: `change` does what was asked for.
fn answered(all: &mut [Question], id: u64, yes: bool, now: u64, change: impl FnOnce(&Wish) -> Result<(), String>) -> Result<(), String> {
    let question = all.iter_mut().find(|question| question.id == id && question.outcome.is_none() && question.until > now).ok_or(OVER)?;
    let made = if yes { change(&question.wish) } else { Ok(()) };
    question.outcome = Some(match &made {
        _ if !yes => Outcome::Refused,
        Ok(()) => Outcome::Allowed,
        Err(why) => Outcome::Failed(why.clone()),
    });
    question.until = now + STANDS;
    made
}

/// The file they stand in.
struct Asks(PathBuf);

impl Asks {
    fn own() -> Self {
        Self(Runtime::locate().dir.join("asks"))
    }

    /// All that is kept of them. What cannot be read asks for nothing.
    fn all(&self) -> Vec<Question> {
        let small = fs::metadata(&self.0).is_ok_and(|meta| meta.len() <= LARGEST);
        let text = if small { fs::read_to_string(&self.0).unwrap_or_default() } else { String::new() };
        J::parse(&text).map(|told| told.arr("asks").iter().filter_map(Question::read).collect()).unwrap_or_default()
    }

    /// Changes them, one process after another. Those that are over go.
    fn change<T>(&self, change: impl FnOnce(&mut Vec<Question>) -> Result<T, String>) -> Result<T, String> {
        let lock = File::options().write(true).create(true).truncate(false).open(self.0.with_extension("lock")).map_err(|e| e.to_string())?;
        let until = Instant::now() + PATIENCE;
        while !crate::sys::try_lock(&lock).map_err(|e| e.to_string())? {
            if Instant::now() >= until {
                return Err("another answer is being carried out: try again".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut all = self.all();
        let before = all.clone();
        let now = records::now();
        all.retain(|question| question.until > now);
        let made = change(&mut all);
        if all != before {
            let text = J::obj().with("version", 1_u64).with("asks", J::Arr(all.iter().map(Question::json).collect())).pretty();
            let fresh = self.0.with_extension(std::process::id().to_string());
            fs::write(&fresh, text).and_then(|()| fs::rename(&fresh, &self.0)).inspect_err(|_| drop(fs::remove_file(&fresh))).map_err(|e| e.to_string())?;
        }
        made
    }
}

/// Those that wait for a person now, the oldest first. It only reads a file.
pub fn waiting() -> Vec<Question> {
    let all = Asks::own().all();
    open(&all, records::now()).cloned().collect()
}

/// Has a person asked, by the window and by each phone that is here: the
/// number of the question.
pub fn ask(by: &str, project: &str, wish: &Wish) -> Result<u64, String> {
    Runtime::locate().ensure_private().map_err(|e| e.to_string())?;
    let mut stood = false;
    let id = Asks::own().change(|all| {
        let before = all.len();
        let id = asked(all, by, project, wish, crate::chat::js::now_ms() as u64)?;
        stood = all.len() == before;
        Ok(id)
    })?;
    if !stood {
        super::revision::rises();
    }
    Ok(id)
}

/// How a question stands that a program waits on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    /// Nobody answered yet: until when they can, in seconds since 1970.
    Waits(u64),
    Answered(Outcome),
    /// Nobody answered in time.
    Over,
}

pub fn stands(id: u64) -> Stands {
    how(&Asks::own().all(), id, records::now())
}

fn how(all: &[Question], id: u64, now: u64) -> Stands {
    match all.iter().find(|question| question.id == id) {
        Some(Question { outcome: Some(outcome), .. }) => Stands::Answered(outcome.clone()),
        Some(question) if question.until > now => Stands::Waits(question.until),
        _ => Stands::Over,
    }
}

/// A person's answer. The first one counts, and makes the change: an error is
/// why that could not be, or that somebody else was first.
pub fn answer(id: u64, yes: bool, change: impl FnOnce(&Wish) -> Result<(), String>) -> Result<(), String> {
    let mut over = false;
    let made = Asks::own().change(|all| {
        let made = answered(all, id, yes, records::now(), change);
        over = made.as_ref().is_err_and(|why| why == OVER);
        made
    });
    if !over {
        super::revision::rises();
    }
    made
}

/// Takes away what nobody answered in time: whoever shows it sees that it is
/// gone.
pub fn ends() {
    let asks = Asks::own();
    let now = records::now();
    let over = asks.all().iter().any(|question| question.outcome.is_none() && question.until <= now);
    if over && asks.change(|_| Ok(())).is_ok() {
        super::revision::rises();
    }
}

/// Has each question end in its time, for as long as any waits: the Core's,
/// which is there also where the command that asked has ended.
pub fn keeps_time() {
    static KEEPS: AtomicBool = AtomicBool::new(false);
    // The Core of a test of the program's parts would find a person's own.
    if cfg!(test) || !Asks::own().0.exists() || KEEPS.swap(true, Ordering::SeqCst) {
        return;
    }
    let keeps = || {
        while !waiting().is_empty() {
            // By the clock and not by a long sleep, in which a computer that
            // sleeps too would count no time.
            std::thread::sleep(ENDS);
            ends();
        }
        KEEPS.store(false, Ordering::SeqCst);
        // One may have come in this very moment.
        if !waiting().is_empty() {
            keeps_time();
        }
    };
    if std::thread::Builder::new().name("asks".into()).spawn(keeps).is_err() {
        KEEPS.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "8f1c02d47ab95e3360cc1f2a9b7e54d1";
    const B: &str = "0c4f6d2e8a1b4c5d9e7f3a2b1c0d9e8f";

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn gets(phone: &str, adds: &[&str]) -> Wish {
        Wish { phone: phone.into(), adds: names(adds), ..Wish::default() }
    }

    fn all(phone: &str, adds: &[&str]) -> Wish {
        Wish { all: true, ..gets(phone, adds) }
    }

    fn loses(phone: &str, leaves: &[&str]) -> Wish {
        Wish { phone: phone.into(), leaves: names(leaves), ..Wish::default() }
    }

    fn asks(all: &mut Vec<Question>, wish: &Wish, seconds: u64) -> Result<u64, String> {
        asked(all, "Claude Code", "orbit", wish, seconds * 1000)
    }

    #[test]
    fn the_same_question_stands_once_and_ends_with_no_answer_after_ten_minutes() {
        let mut kept = Vec::new();
        let first = asks(&mut kept, &gets(A, &["studio", "pc"]), 100).unwrap();
        // Also in another order, and by an agent whose command was ended.
        assert_eq!(asks(&mut kept, &gets(A, &["pc", "studio"]), 200), Ok(first));
        let other = asks(&mut kept, &gets(B, &["studio", "pc"]), 200).unwrap();
        assert!(other > first);
        assert_eq!(open(&kept, 200).map(|question| question.id).collect::<Vec<_>>(), [first, other]);
        assert_eq!((how(&kept, first, 699), how(&kept, first, 700)), (Stands::Waits(700), Stands::Over));
        assert_eq!(answered(&mut kept, first, true, 700, |_| panic!("nobody allowed it in time")), Err(OVER.into()));
        // The next one is another, whatever the clock says by then.
        assert!(asks(&mut kept, &gets(A, &["studio"]), 0).unwrap() > other);
    }

    #[test]
    fn the_first_answer_counts_and_makes_the_change() {
        let mut kept = Vec::new();
        let wish = gets(A, &["studio"]);
        let id = asks(&mut kept, &wish, 100).unwrap();
        let mut made = None;
        answered(&mut kept, id, true, 150, |wish| {
            made = Some(wish.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(made, Some(wish));
        assert_eq!(how(&kept, id, 160), Stands::Answered(Outcome::Allowed));
        assert_eq!(answered(&mut kept, id, false, 151, |_| Ok(())), Err(OVER.into()));
        assert_eq!(how(&kept, id, 160), Stands::Answered(Outcome::Allowed));
        // Allowed, and not to be done: whoever asked hears why, as does the
        // person.
        let id = asks(&mut kept, &loses(A, &["pc"]), 200).unwrap();
        assert_eq!(answered(&mut kept, id, true, 201, |_| Err("This phone is not here any more.".into())), Err("This phone is not here any more.".into()));
        assert_eq!(how(&kept, id, 202), Stands::Answered(Outcome::Failed("This phone is not here any more.".into())));
    }

    #[test]
    fn a_no_holds_for_ten_minutes_for_all_that_was_in_the_question() {
        let mut kept = Vec::new();
        let id = asks(&mut kept, &gets(A, &["studio", "pc"]), 100).unwrap();
        answered(&mut kept, id, false, 110, |_| panic!("nobody allowed it")).unwrap();
        assert_eq!(how(&kept, id, 110), Stands::Answered(Outcome::Refused));
        for again in [gets(A, &["studio", "pc"]), gets(A, &["pc"]), gets(A, &["pc", "attic"]), all(A, &["attic", "pc", "studio"])] {
            assert!(asks(&mut kept, &again, 120).unwrap_err().starts_with("A person said no to this."), "{again:?}");
        }
        // Another computer, another phone, and the other way round are other
        // questions.
        for other in [gets(A, &["attic"]), gets(B, &["studio"]), loses(A, &["studio"])] {
            let id = asks(&mut kept, &other, 120).unwrap();
            answered(&mut kept, id, true, 121, |_| Ok(())).unwrap();
        }
        assert!(asks(&mut kept, &gets(A, &["pc"]), 709).is_err());
        assert!(asks(&mut kept, &gets(A, &["pc"]), 710).is_ok());
        // Who may not have all may not have one of them either.
        let id = asks(&mut kept, &all(B, &["studio"]), 800).unwrap();
        answered(&mut kept, id, false, 801, |_| Ok(())).unwrap();
        assert!(asks(&mut kept, &gets(B, &["attic"]), 802).is_err());
    }

    #[test]
    fn a_program_cannot_bury_a_person_in_questions() {
        let mut kept = Vec::new();
        for n in 0..MOST {
            asks(&mut kept, &gets(A, &[&format!("computer-{n}")]), 100).unwrap();
        }
        assert!(asks(&mut kept, &gets(A, &["one-more"]), 101).is_err());
        assert_eq!(kept.len(), MOST);
        let first = kept[0].id;
        answered(&mut kept, first, false, 102, |_| Ok(())).unwrap();
        assert!(asks(&mut kept, &gets(A, &["one-more"]), 103).is_ok());
    }

    #[test]
    fn what_is_kept_is_read_again_and_anything_else_asks_for_nothing() {
        let dir = std::env::temp_dir().join(format!("moonship-asks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = Asks(dir.join("asks"));
        assert_eq!(file.all(), []);
        let now = crate::chat::js::now_ms() as u64;
        let id = file.change(|kept| asked(kept, "Claude Code", "Kaan\u{2019}s \"site\"", &all(A, &["studio"]), now)).unwrap();
        let [question] = &file.all()[..] else { panic!() };
        assert_eq!((question.id, question.by.as_str(), question.project.as_str(), &question.wish), (id, "Claude Code", "Kaan\u{2019}s \"site\"", &all(A, &["studio"])));
        for outcome in [Outcome::Allowed, Outcome::Refused, Outcome::Failed("It was away.".into())] {
            let question = Question { outcome: Some(outcome), ..question.clone() };
            assert_eq!(Question::read(&question.json()), Some(question));
        }
        // One that is over is not kept.
        file.change(|kept| {
            kept[0].until = 1;
            Ok(())
        })
        .unwrap();
        file.change(|kept| {
            assert_eq!(*kept, []);
            Ok(())
        })
        .unwrap();
        for other in ["", "x", "[]", r#"{"asks":[{"id":1}]}"#, r#"{"asks":[{"id":1,"phone":"a","adds":[],"leaves":[],"until":99999999999,"outcome":"maybe"}]}"#] {
            fs::write(&file.0, other).unwrap();
            assert_eq!(file.all(), [], "{other}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
