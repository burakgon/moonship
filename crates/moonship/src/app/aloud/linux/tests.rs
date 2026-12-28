//! Speech Dispatcher, and a program that says a sentence, each played by a
//! stand-in: nothing here makes a sound.
use super::*;
use std::net::Shutdown;
use std::os::unix::net::UnixListener;
use std::path::Path;

/// How long a test waits for what is to come.
const SOON: Duration = Duration::from_secs(10);

fn sentence(n: u64, text: &str, language: Option<&'static str>) -> Sentence {
    Sentence { n, text: text.into(), language }
}

/// A folder of a test's own, which goes with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("ms-aloud-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the voice tells, until that is `last`.
fn told_until(voice: &mut dyn Voice, last: &Told) -> Vec<Told> {
    let (mut all, until) = (vec![], crate::patience::patience());
    while all.last() != Some(last) {
        assert!(Instant::now() < until, "{last:?} is not told: {all:?}");
        all.extend(voice.told(Instant::now()));
        std::thread::sleep(Duration::from_millis(2));
    }
    all
}

/// Speech Dispatcher as it answers: it takes all it is given, and tells of a
/// message only that it was cancelled. What it was asked, line by line, and
/// each link with it, by which a test tells the rest.
fn service(at: &Path) -> (Receiver<String>, Receiver<UnixStream>) {
    let listener = UnixListener::bind(at).unwrap();
    let ((tells, asked), (gives, links)) = (mpsc::channel(), mpsc::channel());
    std::thread::spawn(move || {
        let mut id = 20;
        for link in listener.incoming().map_while(Result::ok) {
            let mut answers = link.try_clone().unwrap();
            let _ = gives.send(link.try_clone().unwrap());
            let mut lines = BufReader::new(link).lines().map_while(Result::ok);
            while let Some(line) = lines.next() {
                let answer = match line.as_str() {
                    "SPEAK" => {
                        let _ = answers.write_all(b"230 OK RECEIVING DATA\r\n");
                        let text: Vec<String> = lines.by_ref().take_while(|line| line != ".").collect();
                        id += 1;
                        let _ = tells.send(text.join("\n"));
                        let _ = answers.write_all(format!("225-{id}\r\n225 OK MESSAGE QUEUED\r\n").as_bytes());
                        continue;
                    }
                    // What it cancels it tells before it answers.
                    "CANCEL SELF" => format!("703-{id}\r\n703-1\r\n703 CANCELED\r\n210 OK CANCELED\r\n"),
                    "SET SELF LANGUAGE xx" => "409 ERR NO SUCH LANGUAGE\r\n".to_owned(),
                    "QUIT" => "231 HAPPY HACKING\r\n".to_owned(),
                    _ => "208 OK SET\r\n".to_owned(),
                };
                let _ = tells.send(line);
                let _ = answers.write_all(answer.as_bytes());
            }
        }
    });
    (asked, links)
}

/// The next `count` lines the service was asked.
fn asked(from: &Receiver<String>, count: usize) -> Vec<String> {
    (0..count).map(|_| from.recv_timeout(SOON).expect("the service is asked")).collect()
}

fn tells(link: &mut UnixStream, what: u16, id: u64, mark: Option<&str>) {
    let mark = mark.map(|mark| format!("{what}-{mark}\r\n")).unwrap_or_default();
    link.write_all(format!("{what}-{id}\r\n{what}-1\r\n{mark}{what} SO\r\n").as_bytes()).unwrap();
}

const HELLO: [&str; 4] = ["SET SELF CLIENT_NAME user:moonship:reader", "SET SELF PRIORITY MESSAGE", "SET SELF NOTIFICATION ALL ON", "SET SELF SSML_MODE ON"];

fn speaker(at: PathBuf) -> Box<dyn Voice> {
    Speaker::begin(&Waker::default(), move |orders, own, teller| Service::new(orders, own, teller, at).run()).unwrap()
}

#[test]
fn speech_dispatcher_says_a_sentence_after_the_other_and_tells_its_words() {
    let folder = Folder::new("says");
    let at = folder.0.join("speechd.sock");
    let (heard, links) = service(&at);
    let mut voice = speaker(at);
    voice.say(vec![sentence(1, "Bak: a < b.", Some("tr")), sentence(2, "Run it.", Some("en")), sentence(3, "Go.", Some("en"))], 1.5);
    let mut link = links.recv_timeout(SOON).unwrap();
    assert_eq!(asked(&heard, 4), HELLO);
    let first = r#"<speak><mark name="0"/>Bak: <mark name="1"/>a <mark name="2"/>&lt; <mark name="3"/>b.</speak>"#;
    assert_eq!(asked(&heard, 3), ["SET SELF RATE 39", "SET SELF LANGUAGE tr", first]);
    tells(&mut link, BEGAN, 21, None);
    tells(&mut link, MARK, 21, Some("0"));
    tells(&mut link, MARK, 21, Some("3"));
    // One that is none of ours, and one that is of nothing it says.
    tells(&mut link, MARK, 21, Some("x"));
    tells(&mut link, MARK, 7, Some("1"));
    tells(&mut link, ENDED, 21, None);
    let told = told_until(&mut *voice, &Told::Said(1));
    assert_eq!(told, [Told::Began(1), Told::Word(1, 0..4), Told::Word(1, 9..11), Told::Said(1)]);
    assert_eq!(asked(&heard, 2), ["SET SELF LANGUAGE en", r#"<speak><mark name="0"/>Run <mark name="1"/>it.</speak>"#]);
    assert!(voice.words());

    // A voice that tells none of the words of a sentence tells no words.
    tells(&mut link, BEGAN, 22, None);
    tells(&mut link, ENDED, 22, None);
    assert_eq!(told_until(&mut *voice, &Told::Said(2)), [Told::Began(2), Told::Said(2)]);
    assert!(!voice.words());
    // The language is the same.
    assert_eq!(asked(&heard, 1), [r#"<speak><mark name="0"/>Go.</speak>"#]);
    tells(&mut link, MARK, 23, Some("0"));
    tells(&mut link, ENDED, 23, None);
    assert_eq!(told_until(&mut *voice, &Told::Said(3)), [Told::Word(3, 0..3), Told::Said(3)]);
    assert!(voice.words());
    drop(voice);
    assert_eq!(asked(&heard, 1), ["QUIT"]);
}

#[test]
fn speech_dispatcher_stops_at_once_and_says_the_newest() {
    let folder = Folder::new("stops");
    let at = folder.0.join("speechd.sock");
    let (heard, links) = service(&at);
    let mut voice = speaker(at);
    voice.say(vec![sentence(1, "One.", None), sentence(2, "Two.", None)], 1.);
    let mut link = links.recv_timeout(SOON).unwrap();
    assert_eq!(asked(&heard, 6)[4..], ["SET SELF RATE 0", r#"<speak><mark name="0"/>One.</speak>"#]);
    voice.stop();
    assert_eq!(asked(&heard, 1), ["CANCEL SELF"]);
    voice.say(vec![sentence(5, "Five.", None), sentence(6, "Six.", None)], 0.75);
    assert_eq!(asked(&heard, 2), ["SET SELF RATE -47", r#"<speak><mark name="0"/>Five.</speak>"#]);
    // In place of what it says.
    voice.say(vec![sentence(8, "Eight.", None), sentence(9, "Nine.", None)], 0.75);
    assert_eq!(asked(&heard, 3), ["CANCEL SELF", "SET SELF RATE -47", r#"<speak><mark name="0"/>Eight.</speak>"#]);
    // Another program cancels all that is said: that is no end of it.
    tells(&mut link, BEGAN, 23, None);
    tells(&mut link, CANCELLED, 23, None);
    assert_eq!(told_until(&mut *voice, &Told::Stopped(8)), [Told::Began(8), Told::Stopped(8)]);
    assert!(heard.recv_timeout(Duration::from_millis(100)).is_err(), "the next is not said");
}

#[test]
fn speech_dispatcher_that_ends_or_refuses_is_told_and_begun_with_anew() {
    let folder = Folder::new("ends");
    let at = folder.0.join("speechd.sock");
    let (heard, links) = service(&at);
    let mut voice = speaker(at);
    voice.say(vec![sentence(1, "One.", Some("en"))], 1.);
    let link = links.recv_timeout(SOON).unwrap();
    asked(&heard, 7);
    link.shutdown(Shutdown::Both).unwrap();
    let ended = Told::Failed(1, "Speech Dispatcher ended".into());
    assert_eq!(told_until(&mut *voice, &ended), std::slice::from_ref(&ended));
    // The language is told to the new one too.
    voice.say(vec![sentence(2, "Two.", Some("en"))], 1.);
    let link = links.recv_timeout(SOON).unwrap();
    assert_eq!(asked(&heard, 7)[..4], HELLO);
    // One that ends with nothing to say is nobody's trouble.
    voice.stop();
    assert_eq!(asked(&heard, 1), ["CANCEL SELF"]);
    link.shutdown(Shutdown::Both).unwrap();
    voice.say(vec![sentence(3, "Üç.", Some("xx"))], 1.);
    links.recv_timeout(SOON).unwrap();
    let refused = Told::Failed(3, "Speech Dispatcher says “ERR NO SUCH LANGUAGE”".into());
    assert_eq!(told_until(&mut *voice, &refused), std::slice::from_ref(&refused));
}

#[test]
fn what_the_service_says_is_read_whole_in_every_form() {
    let mut said = vec![];
    heard(&b"208 OK SET\r\n225-7\r\n225 OK MESSAGE QUEUED\r\nnonsense\r\n700-7\r\n700-1\r\n700-12\r\n700 INDEX MARK\r\n701-7\n701-1\n701 BEGIN\n"[..], |says| said.push(says));
    let words = |all: &[&str]| all.iter().map(|&word| word.to_owned()).collect::<Vec<_>>();
    assert_eq!(said, [
        Says::Answer(208, words(&["OK SET"])),
        Says::Answer(225, words(&["7", "OK MESSAGE QUEUED"])),
        Says::Happened(MARK, words(&["7", "1", "12"])),
        Says::Happened(BEGAN, words(&["7", "1"])),
        Says::Gone,
    ]);
}

/// Each word has its mark, what the service would read as its own is said as
/// letters, and no line of a sentence is the one that ends it.
#[test]
fn a_sentence_is_marked_word_by_word() {
    let (text, words) = marked("  Şu 🚀 <b>&\n. ");
    assert_eq!(text, r#"<speak>  <mark name="0"/>Şu <mark name="1"/>🚀 <mark name="2"/>&lt;b&gt;&amp; <mark name="3"/>.</speak>"#);
    assert_eq!(words, [2..5, 6..10, 11..15, 16..17]);
    assert_eq!([0.75, 1., 1.25, 1.5].map(rate), [-47, 0, 19, 39]);
}

/// A program that notes what it was asked to say, and says it for as long as
/// `goes on` is there.
fn program(folder: &Folder) -> PathBuf {
    let program = folder.0.join("speaks");
    let script = "#!/bin/sh\ncd \"${0%/*}\"\necho \"$* | $(cat)\" >> asked\necho $$ > pid\n[ ! -e fails ] || exit 1\n[ ! -e 'goes on' ] || exec sleep 60\n";
    // By a program of its own: what this process has open to write into, one
    // begun beside it has too, and then it cannot be run.
    let mut writes = Command::new("/bin/sh").args(["-c", "cat > \"$0\" && chmod 700 \"$0\""]).arg(&program).stdin(Stdio::piped()).spawn().unwrap();
    writes.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(writes.wait().unwrap().success());
    program
}

#[test]
fn a_program_says_a_sentence_after_the_other_and_is_ended_to_stop_it() {
    let folder = Folder::new("program");
    let asked = || std::fs::read_to_string(folder.0.join("asked")).unwrap_or_default();
    let speaks = program(&folder);
    let mut voice = Speaker::begin(&Waker::default(), move |orders, _, teller| by_program(speaks, &orders, &teller)).unwrap();
    voice.say(vec![sentence(1, "Bir şey.", Some("tr")), sentence(2, "And -v this.", None)], 1.);
    assert_eq!(told_until(&mut *voice, &Told::Said(2)), [Told::Began(1), Told::Said(1), Told::Began(2), Told::Said(2)]);
    // What is read is nowhere among what it is started with.
    assert_eq!(asked(), "--stdin -b 1 -s 175 -v tr | Bir şey.\n--stdin -b 1 -s 175 | And -v this.\n");
    assert!(!voice.words());

    std::fs::write(folder.0.join("goes on"), "").unwrap();
    let _ = std::fs::remove_file(folder.0.join("pid"));
    voice.say(vec![sentence(3, "Three.", None), sentence(4, "Four.", None)], 1.5);
    assert_eq!(told_until(&mut *voice, &Told::Began(3)), [Told::Began(3)]);
    let until = crate::patience::patience();
    let pid = loop {
        if let Some(pid) = std::fs::read_to_string(folder.0.join("pid")).ok().filter(|pid| pid.ends_with('\n')) {
            break pid.trim().to_owned();
        }
        assert!(Instant::now() < until, "it does not begin");
        std::thread::sleep(Duration::from_millis(5));
    };
    voice.stop();
    while Path::new("/proc").join(&pid).exists() {
        assert!(Instant::now() < until, "it goes on");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(voice.told(Instant::now()), []);
    std::fs::remove_file(folder.0.join("goes on")).unwrap();
    std::fs::write(folder.0.join("fails"), "").unwrap();
    voice.say(vec![sentence(5, "Five.", None), sentence(6, "Six.", None)], 1.5);
    let failed = Told::Failed(5, format!("{} could not", folder.0.join("speaks").display()));
    assert_eq!(told_until(&mut *voice, &failed), [Told::Began(5), failed.clone()]);
    assert_eq!(asked().lines().skip(2).collect::<Vec<_>>(), ["--stdin -b 1 -s 262 | Three.", "--stdin -b 1 -s 262 | Five."]);
}

#[test]
fn a_program_that_is_not_there_is_told() {
    let mut voice = Speaker::begin(&Waker::default(), |orders, _, teller| by_program("/nowhere/speaks".into(), &orders, &teller)).unwrap();
    voice.say(vec![sentence(1, "One.", None)], 1.);
    let until = crate::patience::patience();
    let told = loop {
        let told = voice.told(Instant::now());
        if !told.is_empty() {
            break told;
        }
        assert!(Instant::now() < until, "nothing is told");
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(matches!(&told[..], [Told::Failed(1, _)]), "{told:?}");
}
