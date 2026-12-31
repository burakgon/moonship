//! What a device and its apps write: from now on, or what they wrote in the
//! last seconds. Of an app it is what the app itself says and what it brought
//! along, without the thousand lines that the system writes in its name.
use super::android::sdk::Sdk;
use super::device::{Device, System};
use super::{act, apple, tool};
use crate::chat::js::J;
use std::io::{BufRead, BufReader, IsTerminal, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How the lines of one device are read.
#[derive(Clone, Copy)]
enum Of {
    /// All of them, as they are.
    All,
    /// An app's, each an object of Apple's.
    Apple,
    /// An app's, by the number of the user that Android has for it.
    Android(u32),
}

/// One line of an app: how grave it is, when, and what it says.
#[derive(Debug, PartialEq, Eq)]
struct Line {
    grave: Grave,
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grave {
    No,
    Warning,
    Error,
}

/// Writes them out until they end, `long` is over, or nobody reads on.
pub fn run(device: &Device, app: Option<&str>, long: Option<Duration>, last: Option<Duration>) -> Result<(), String> {
    let (mut command, of) = match device.system {
        System::Ios => of_apple(device, app, last)?,
        System::Android => of_android(device, app, last)?,
    };
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|why| format!("The logs cannot be read: {why}"))?;
    let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let ended = Arc::new(AtomicBool::new(false));
    let (done, colored) = (ended.clone(), std::io::stdout().is_terminal());
    let writes = std::thread::spawn(move || {
        let mut to = std::io::stdout().lock();
        let mut lines = BufReader::new(out).split(b'\n');
        while let Some(Ok(line)) = lines.next() {
            let line = String::from_utf8_lossy(&line);
            let written = match of {
                Of::All => writeln!(to, "{line}"),
                Of::Apple => apples(&line).map_or(Ok(()), |line| write_line(&mut to, &line, colored)),
                Of::Android(uid) => androids(&line, uid).map_or(Ok(()), |line| write_line(&mut to, &line, colored)),
            };
            if written.and_then(|()| to.flush()).is_err() {
                break;
            }
        }
        done.store(true, Ordering::Relaxed);
    });
    let says = std::thread::spawn(move || BufReader::new(err).lines().map_while(Result::ok).filter(|line| !line.starts_with("getpwuid_r") && !line.starts_with("Filtering the log") && !line.trim().is_empty()).last());
    let until = long.map(|long| Instant::now() + long);
    let mut early = None;
    while !ended.load(Ordering::Relaxed) && until.is_none_or(|until| Instant::now() < until) {
        early = child.try_wait().ok().flatten();
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    let _ = writes.join();
    match early {
        Some(end) if !end.success() => Err(says.join().ok().flatten().unwrap_or_else(|| "The logs ended.".into())),
        _ => Ok(()),
    }
}

fn write_line(to: &mut impl Write, line: &Line, colored: bool) -> std::io::Result<()> {
    match line.grave {
        Grave::Error if colored => writeln!(to, "\x1b[31m{}\x1b[m", line.text),
        Grave::Warning if colored => writeln!(to, "\x1b[33m{}\x1b[m", line.text),
        _ => writeln!(to, "{}", line.text),
    }
}

fn of_apple(device: &Device, app: Option<&str>, last: Option<Duration>) -> Result<(Command, Of), String> {
    let developer = apple::developer().ok_or(act::NO_XCODE)?;
    let mut words: Vec<String> = ["spawn", &device.id, "log"].map(str::to_owned).into();
    match last {
        Some(last) => words.extend(["show".into(), "--last".into(), format!("{}s", last.as_secs().max(1)), "--info".into(), "--debug".into()]),
        None => words.extend(["stream", "--level", "debug"].map(str::to_owned)),
    }
    let of = if let Some(app) = app {
        // Its lines go by its program, whose name is its own affair.
        let program = apple::program_of(&developer, &device.id, app)?;
        words.extend(["--style".into(), "ndjson".into(), "--predicate".into(), format!("process == \"{}\"", program.replace('"', ""))]);
        Of::Apple
    } else {
        words.extend(["--style", "compact"].map(str::to_owned));
        Of::All
    };
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    Ok((apple::simctl(&developer, &words), of))
}

fn of_android(device: &Device, app: Option<&str>, last: Option<Duration>) -> Result<(Command, Of), String> {
    let serial = device.serial.as_deref().ok_or_else(|| format!("{} is off.", device.name))?;
    let adb = Sdk::find().ok_or(act::NO_ANDROID)?.adb();
    let of = if let Some(app) = app {
        let told = tool::run(Command::new(&adb).args(["-s", serial, "shell", "pm", "list", "packages", "-U", app]), None, Duration::from_secs(10))?.text();
        Of::Android(user_of(&told, app).ok_or_else(|| format!("“{app}” is not on {}. moonship device apps shows what is.", device.name))?)
    } else {
        Of::All
    };
    let how = if app.is_some() { "-v threadtime -v uid" } else { "-v threadtime" };
    // By the clock of the device, which need not be that of this computer.
    let line = match last {
        Some(last) => format!("logcat -d {how} -T \"$(date -d @$(($(date +%s)-{})) '+%m-%d %H:%M:%S.000')\"", last.as_secs().max(1)),
        None => format!("logcat {how} -T 1"),
    };
    let mut command = Command::new(&adb);
    command.args(["-s", serial, "shell", &line]);
    Ok((command, of))
}

/// The number of an app's user, in `package:dev.me uid:10234`.
fn user_of(told: &str, app: &str) -> Option<u32> {
    told.lines().find_map(|line| {
        let (name, uid) = line.trim().strip_prefix("package:")?.split_once(" uid:")?;
        if name == app { uid.split(',').next()?.trim().parse().ok() } else { None }
    })
}

/// A line of Apple's, where it is the app's own: said by its program or by
/// what lies within it, or under a name that is not the system's.
fn apples(line: &str) -> Option<Line> {
    let told = J::parse(line)?;
    let word = |key: &str| told.str(key).unwrap_or_default();
    let of = word("subsystem");
    let own = word("senderImagePath").contains("/Containers/Bundle/") || of.contains('.');
    if word("eventType") != "logEvent" || of.starts_with("com.apple.") || !own {
        return None;
    }
    let (grave, mark) = match word("messageType") {
        "Error" => (Grave::Error, "error "),
        "Fault" => (Grave::Error, "fault "),
        _ => (Grave::No, ""),
    };
    let from = match (of, word("category")) {
        ("", _) => String::new(),
        (_, "") => format!("[{of}] "),
        (_, category) => format!("[{category}] "),
    };
    // Its day is today, and its zone this computer's.
    let time = word("timestamp").split(' ').nth(1).and_then(|time| time.get(..12)).unwrap_or_default();
    Some(Line { grave, text: format!("{time}  {mark}{from}{}", word("eventMessage")) })
}

/// A line of Android's, where the app's user wrote it.
fn androids(line: &str, uid: u32) -> Option<Line> {
    let mut rest = line.trim_end_matches('\r');
    let mut next = || {
        rest = rest.trim_start();
        let (word, more) = rest.split_once(' ')?;
        rest = more;
        Some(word)
    };
    let (_, time, user, _, _, level) = (next()?, next()?, next()?, next()?, next()?, next()?);
    if user.trim_end_matches(':').parse() != Ok(uid) {
        return None;
    }
    let grave = match level {
        "E" | "F" => Grave::Error,
        "W" => Grave::Warning,
        _ => Grave::No,
    };
    let (tag, words) = rest.split_once(": ").unwrap_or((rest.trim_end_matches(':'), ""));
    Some(Line { grave, text: format!("{time}  {level} {}: {words}", tag.trim()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_an_apple_app_its_own_lines_are_told_and_none_of_the_systems() {
        let line = |sender: &str, of: &str, kind: &str, event: &str| format!(r#"{{"timestamp":"2026-12-31 14:49:39.990123+0300","eventType":"{event}","messageType":"{kind}","subsystem":"{of}","category":"net","senderImagePath":"{sender}","eventMessage":"counted 1"}}"#);
        let own = "/a/data/Containers/Bundle/Application/E6/Spike.app/Spike";
        let system = "/r/System/Library/Frameworks/UIKit.framework/UIKit";
        let told = |line: String| apples(&line).map(|line| (line.grave, line.text));
        assert_eq!(told(line(own, "", "Default", "logEvent")), Some((Grave::No, "14:49:39.990  counted 1".into())));
        assert_eq!(told(line(system, "dev.me", "Error", "logEvent")), Some((Grave::Error, "14:49:39.990  error [net] counted 1".into())));
        assert_eq!(told(line(system, "com.apple.UIKit", "Error", "logEvent")), None);
        assert_eq!(told(line(own, "com.apple.libsystem.libdispatch", "Fault", "logEvent")), None);
        assert_eq!(told(line(system, "", "Default", "logEvent")), None);
        assert_eq!(told(line(own, "", "Default", "activityCreateEvent")), None);
        assert_eq!(apples("Filtering the log data"), None);
    }

    #[test]
    fn of_an_android_app_the_lines_of_its_user_are_told() {
        let line = "12-31 14:49:39.990 10234:  1234  1240 E My Tag  : it broke: twice";
        assert_eq!(androids(line, 10234), Some(Line { grave: Grave::Error, text: "14:49:39.990  E My Tag: it broke: twice".into() }));
        assert_eq!(androids(line, 10235), None);
        assert_eq!(androids("--------- beginning of main", 10234), None);
        assert_eq!(androids("12-31 14:49:39.990  root:  1234  1240 I x: y", 10234), None);
        assert_eq!(user_of("package:dev.me.other uid:10111\npackage:dev.me uid:10234\n", "dev.me"), Some(10234));
    }
}
