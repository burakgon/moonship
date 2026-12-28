//! The reader with a voice that does what a test says. The cases are those of
//! T3 Code's `readAloud.test.ts`, under the MIT License: see LICENSE-T3CODE.
use super::*;
use std::cell::RefCell;

/// What the voice was asked, how often it was stopped, and what it tells next.
#[derive(Default)]
struct Script {
    asked: Vec<(Vec<Sentence>, f64)>,
    stops: usize,
    tells: Vec<Told>,
    wordless: bool,
}

#[derive(Clone, Default)]
struct Scripted(Rc<RefCell<Script>>);

impl Voice for Scripted {
    fn say(&mut self, all: Vec<Sentence>, speed: f64) {
        self.0.borrow_mut().asked.push((all, speed));
    }
    fn stop(&mut self) {
        self.0.borrow_mut().stops += 1;
    }
    fn told(&mut self, _: Instant) -> Vec<Told> {
        std::mem::take(&mut self.0.borrow_mut().tells)
    }
    fn words(&self) -> bool {
        !self.0.borrow().wordless
    }
}

/// A window that reads, its voice, and the time.
struct Desk {
    route: Connection,
    aloud: Aloud,
    voice: Scripted,
    now: Instant,
}

impl Desk {
    fn new() -> Desk {
        let voice = Scripted::default();
        Desk { route: Connection::default(), aloud: Aloud { voice: Some(Some(Box::new(voice.clone()))), ..Aloud::default() }, voice, now: Instant::now() }
    }

    fn read(&mut self, item: &str, answer: &str) {
        assert!(self.aloud.read(Of { route: self.route.clone(), chat: 7, item: item.into() }, answer, Folds::new(), self.now));
    }

    /// What the voice was asked to say last: each sentence, and how fast.
    fn asked(&self) -> (Vec<String>, f64) {
        let script = self.voice.0.borrow();
        let (all, speed) = script.asked.last().expect("the voice was asked");
        (all.iter().map(|sentence| sentence.text.clone()).collect(), *speed)
    }

    fn times(&self) -> usize {
        self.voice.0.borrow().asked.len()
    }

    /// The number of the `k`th sentence it was asked to say last.
    fn n(&self, k: usize) -> u64 {
        self.voice.0.borrow().asked.last().unwrap().0[k].n
    }

    fn tells(&mut self, told: Told) -> bool {
        self.voice.0.borrow_mut().tells.push(told);
        self.aloud.wake(self.now)
    }

    /// The voice is at `word` of the `k`th sentence it was asked to say.
    fn at(&mut self, k: usize, word: &str) {
        let (n, from) = (self.n(k), self.asked().0[k].find(word).unwrap());
        self.tells(Told::Began(n));
        assert!(self.tells(Told::Word(n, from..from + word.len())), "{word}");
    }

    /// What is lit of the answer: the block, and the word.
    fn lit(&self) -> Option<(String, Option<String>)> {
        let lit = self.aloud.lit()?;
        Some((lit.answer[lit.block.clone()].to_owned(), lit.word.map(|word| lit.answer[word].to_owned())))
    }

    fn reads(&self, item: &str) -> Option<bool> {
        self.aloud.reads(&self.route, 7, item)
    }
}

#[test]
fn only_the_newest_answer_is_read_and_nothing_is_told_of_the_one_before() {
    let mut desk = Desk::new();
    desk.read("1", "The first one. It goes on.");
    let old = desk.n(0);
    desk.read("2", "The second.");
    assert_eq!((desk.asked().0, desk.reads("1"), desk.reads("2")), (vec!["The second.".to_owned()], None, Some(false)));
    for told in [Told::Began(old), Told::Word(old, 0..3), Told::Said(old + 1), Told::Failed(old, "gone".into())] {
        assert!(!desk.tells(told.clone()), "{told:?}");
    }
    assert_eq!((desk.reads("2"), desk.aloud.take_failed()), (Some(false), None));
    let n = desk.n(0);
    assert!(desk.tells(Told::Began(n)) && desk.tells(Told::Said(n)));
    assert_eq!((desk.reads("2"), desk.lit()), (None, None));
}

#[test]
fn a_pause_stays_and_goes_on_at_the_word_it_was_at() {
    let mut desk = Desk::new();
    // Before the voice began as well as after.
    desk.read("1", "Run the tests now. Then push it.");
    let early = desk.n(0);
    desk.aloud.toggle(desk.now);
    assert!(!desk.tells(Told::Began(early)) && desk.reads("1") == Some(true));
    desk.aloud.toggle(desk.now);
    assert_eq!(desk.asked().0, ["Run the tests now.", "Then push it."]);
    desk.at(0, "tests");
    desk.aloud.pause();
    let (stops, late) = (desk.voice.0.borrow().stops, desk.n(0));
    desk.aloud.pause();
    assert_eq!(desk.voice.0.borrow().stops, stops);
    assert!(!desk.tells(Told::Said(late)));
    // Its word stays lit meanwhile.
    assert_eq!(desk.lit(), Some(("Run the tests now. Then push it.".into(), Some("tests".into()))));
    desk.aloud.toggle(desk.now);
    assert_eq!((desk.asked().0, desk.reads("1")), (vec!["tests now.".to_owned(), "Then push it.".to_owned()], Some(false)));
    // Something else on the computer that stops it pauses it.
    desk.at(1, "push");
    let n = desk.n(1);
    assert!(desk.tells(Told::Stopped(n)) && desk.reads("1") == Some(true));
    desk.aloud.toggle(desk.now);
    assert_eq!(desk.asked().0, ["push it."]);
    desk.aloud.stop();
    assert_eq!((desk.reads("1"), desk.lit()), (None, None));
}

#[test]
fn another_speed_reads_on_from_the_word_and_leaves_a_pause_as_it_is() {
    let mut desk = Desk::new();
    desk.read("1", "Run the tests now. Then push it.");
    // Asked for before the voice began, it is from where that was to.
    desk.aloud.set_speed(1.25, desk.now);
    assert_eq!(desk.asked(), (vec!["Run the tests now.".to_owned(), "Then push it.".to_owned()], 1.25));
    desk.at(1, "push");
    desk.aloud.set_speed(1.5, desk.now);
    assert_eq!(desk.asked(), (vec!["push it.".to_owned()], 1.5));
    desk.aloud.toggle(desk.now);
    let times = desk.times();
    desk.aloud.set_speed(0.75, desk.now);
    assert_eq!((desk.times(), desk.reads("1")), (times, Some(true)));
    desk.aloud.toggle(desk.now);
    assert_eq!(desk.asked(), (vec!["push it.".to_owned()], 0.75));
    // The next answer is read as fast as the last was.
    desk.read("2", "Short.");
    assert_eq!(desk.asked().1, 0.75);
}

#[test]
fn the_word_that_is_said_is_lit_where_it_is_written() {
    let mut desk = Desk::new();
    desk.read("1", "Intro **bold** words. It is in `src/a.rs:42`.\n\n```sh\nls\ncd\n```\n\nLast part.");
    // The block it begins with, before there is a word.
    assert_eq!(desk.lit(), Some(("Intro **bold** words. It is in `src/a.rs:42`.".into(), None)));
    desk.at(0, "bold");
    assert_eq!(desk.lit().unwrap().1.as_deref(), Some("bold"));
    // "line" is only said: what was lit stays so.
    desk.at(1, "a.rs");
    desk.at(1, "line");
    assert_eq!(desk.lit().unwrap().1.as_deref(), Some("a.rs"));
    desk.at(1, "42");
    assert_eq!(desk.lit().unwrap().1.as_deref(), Some("42"));
    // Code is lit whole, and has nothing of the block before.
    desk.at(2, "lines");
    let (block, word) = desk.lit().unwrap();
    assert!(block.contains("ls\ncd") && word.is_none(), "{block:?} {word:?}");
    let n = desk.n(3);
    desk.tells(Told::Began(n));
    assert_eq!(desk.lit(), Some(("Last part.".into(), None)));
}

#[test]
fn a_voice_that_tells_no_words_has_its_sentence_lit() {
    let mut desk = Desk::new();
    desk.voice.0.borrow_mut().wordless = true;
    desk.read("1", "Run the tests now. Then push it.\n\nDone.");
    let n = desk.n(1);
    desk.tells(Told::Began(n));
    assert!(desk.aloud.lit().unwrap().sentence);
    assert_eq!(desk.lit(), Some(("Run the tests now. Then push it.".into(), Some("Then push it.".into()))));
    // It goes on with the whole of it.
    desk.aloud.toggle(desk.now);
    desk.aloud.toggle(desk.now);
    assert_eq!(desk.asked().0, ["Then push it.", "Done."]);
    // One that is the whole block is lit as that alone.
    let n = desk.n(1);
    desk.tells(Told::Began(n));
    assert_eq!(desk.lit(), Some(("Done.".into(), None)));
}

#[test]
fn a_press_on_a_word_reads_on_from_there() {
    let answer = "First paragraph.\n\nSecond **bold** one.\n\n---\n";
    let mut desk = Desk::new();
    desk.read("1", answer);
    desk.aloud.read_from(answer.find("bold").unwrap(), desk.now);
    assert_eq!(desk.asked().0, ["bold one."]);
    // Back, and also where it was paused.
    desk.aloud.toggle(desk.now);
    desk.aloud.read_from(answer.find("paragraph").unwrap() + 3, desk.now);
    assert_eq!((desk.asked().0, desk.reads("1")), (vec!["paragraph.".to_owned(), "Second bold one.".to_owned()], Some(false)));
    // There is nothing to say from here on.
    let times = desk.times();
    desk.aloud.read_from(answer.find("---").unwrap(), desk.now);
    assert_eq!((desk.times(), desk.reads("1")), (times, Some(false)));
    desk.aloud.stop();
    desk.aloud.read_from(0, desk.now);
    assert_eq!((desk.times(), desk.reads("1")), (times, None));
}

/// What is folded away is not seen, and not said: what is opened while the
/// answer is read is said once it comes to that, and what is shut is left out.
#[test]
fn what_is_opened_meanwhile_is_read_and_what_is_shut_is_not() {
    let answer = "First part here.\n\n<details>\n<summary>The log</summary>\n\nLine one.\n\n</details>\n\nThe end.";
    let log = answer.find("<details").unwrap();
    let open = |open: bool| Folds::from([(log, open)]);
    let mut desk = Desk::new();
    desk.read("1", answer);
    assert_eq!(desk.asked().0, ["First part here.", "The log.", "The end."]);
    desk.at(0, "part");
    let times = desk.times();
    desk.aloud.fold(&Folds::new(), desk.now);
    assert_eq!(desk.times(), times);
    desk.aloud.fold(&open(true), desk.now);
    assert_eq!(desk.asked().0, ["part here.", "The log.", "Line one.", "The end."]);
    // What is read is shut under it: it goes on after that.
    desk.at(2, "one");
    desk.aloud.fold(&open(false), desk.now);
    assert_eq!((desk.asked().0, desk.lit()), (vec!["The end.".to_owned()], Some(("The end.".into(), None))));
    // Nothing of what is left changes: the voice is not asked anew, and what
    // it tells is lit where it is.
    let times = desk.times();
    desk.aloud.fold(&open(true), desk.now);
    desk.at(0, "end");
    assert_eq!((desk.times(), desk.lit()), (times, Some(("The end.".into(), Some("end".into())))));
    // While it is paused nothing is said, and it goes on as it is by then.
    desk.aloud.read_from(answer.find("log<").unwrap(), desk.now);
    desk.aloud.toggle(desk.now);
    let times = desk.times();
    desk.aloud.fold(&open(false), desk.now);
    assert_eq!((desk.times(), desk.reads("1")), (times, Some(true)));
    desk.aloud.toggle(desk.now);
    assert_eq!(desk.asked().0, ["log.", "The end."]);
}

#[test]
fn an_answer_with_nothing_to_say_is_not_read() {
    let mut desk = Desk::new();
    assert!(!desk.aloud.read(Of { route: desk.route.clone(), chat: 7, item: "1".into() }, "---\n\n![a map](map.png)", Folds::new(), desk.now));
    assert_eq!((desk.times(), desk.reads("1")), (0, None));
}

#[test]
fn a_voice_that_does_not_begin_is_told_of_and_then_given_up() {
    let mut desk = Desk::new();
    desk.read("1", "Done.");
    assert_eq!((desk.aloud.wake(desk.now), desk.aloud.says(desk.now)), (false, "Reading aloud"));
    desk.now += PREPARES;
    assert_eq!((desk.aloud.wake(desk.now), desk.aloud.says(desk.now)), (true, "Preparing to read…"));
    let n = desk.n(0);
    desk.tells(Told::Began(n));
    assert_eq!(desk.aloud.says(desk.now), "Reading aloud");
    desk.aloud.toggle(desk.now);
    assert_eq!(desk.aloud.says(desk.now), "Paused");
    // Once it began it may take its time.
    desk.aloud.toggle(desk.now);
    desk.now += GIVEN_UP;
    assert!(desk.aloud.wake(desk.now) && desk.reads("1").is_none());
    assert_eq!(desk.aloud.take_failed().as_deref(), Some("no voice of this computer began to read"));
    // What it says itself of why it cannot.
    desk.read("2", "Done.");
    let n = desk.n(0);
    assert!(desk.tells(Told::Failed(n, "it has no voice".into())));
    assert_eq!((desk.reads("2"), desk.aloud.take_failed().as_deref(), desk.aloud.take_failed()), (None, Some("it has no voice"), None));
}

#[test]
fn what_is_read_goes_on_in_the_window_its_chat_goes_to() {
    let (mut here, mut there) = (Desk::new(), Desk::new());
    there.route = here.route.clone();
    here.read("1", "Run the tests now. Then push it.");
    here.at(1, "push");
    assert!(here.aloud.part(|_, chat| chat == 8).is_none());
    let going = here.aloud.part(|_, chat| chat == 7).unwrap();
    assert_eq!(here.reads("1"), None);
    there.aloud.join(going, there.now);
    assert_eq!((there.reads("1"), there.asked().0), (Some(false), vec!["push it.".to_owned()]));
    // One that was paused says nothing on the way.
    there.aloud.toggle(there.now);
    let going = there.aloud.part(|_, _| true).unwrap();
    let times = here.times();
    here.aloud.join(going, here.now);
    assert_eq!((here.reads("1"), here.times()), (Some(true), times));
    here.aloud.toggle(here.now);
    assert_eq!(here.asked().0, ["push it."]);
}
