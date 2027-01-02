//! What a crash leaves behind: a report of its own, in
//! `~/Library/Logs/Moonship`, which never leaves the Mac. macOS keeps a
//! report of every process that dies, but not what a panic said, nor where
//! in the source it was. And the App, which a panic took from under somebody's
//! hands, opens again.

use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The most reports kept: past them the oldest go.
const KEPT: usize = 20;

/// The bundle of the App that runs here, and since when: nothing where it is
/// not to come back.
static RUNS: OnceLock<(PathBuf, Instant)> = OnceLock::new();
/// Whether a person has a window of it before them.
static IN_FRONT: AtomicBool = AtomicBool::new(false);

/// An App that ends sooner than this after it began has ended as it opened:
/// how often it opens again by itself then, and how, `app::plain` knows. One
/// that ends later stays closed where the one before it ended so a while ago:
/// it would end again, over and over.
pub const RAN: Duration = Duration::from_secs(60);
const BEFORE: Duration = Duration::from_secs(600);
/// How long after a report an App that begins is the one that came back.
const JUST: Duration = Duration::from_secs(60);

/// What a shell says of a command that wrote to a reader that had gone:
/// 128 and SIGPIPE's number.
const READER_LEFT: i32 = 141;
/// And of one that was aborted: 128 and SIGABRT's number.
const ABORTED: i32 = 134;

/// From now on, a panic of this process, `role` as what it is, writes a
/// report before it goes on as it would. A command whose reader has had
/// enough (`moonship agents --json | head`) only ends: that is no crash.
///
/// Of whatever aborts macOS says before all windows that "moonship quit
/// unexpectedly", with Reopen below. Said of the Core, whose next one is there
/// within a moment, or of an App that opens again, that is not true, and a press
/// on it helps nobody. So where the report is there and something comes back by
/// itself, the process leaves without that. An App that stays closed is the
/// system's to tell of.
pub fn report_panics(role: &'static str) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if role == "cli" && reader_left(said(info)) {
            std::process::exit(READER_LEFT);
        }
        let (mut told, mut back) = (false, role != "app");
        if let Some(logs) = logs() {
            let before = last(&logs, role);
            told = write(&logs, role, info).is_ok();
            if let Some((bundle, since)) = RUNS.get()
                && crate::app::plain::opens_again().unwrap_or_else(|| comes_back(since.elapsed(), before))
            {
                let behind = !IN_FRONT.load(Ordering::Relaxed);
                back = crate::again::helper(bundle, behind).arg(std::process::id().to_string()).arg(bundle).spawn().is_ok();
                if back {
                    crate::sys::heir::leaves_nobody();
                }
            }
        }
        previous(info);
        if told && back && cfg!(all(target_os = "macos", panic = "abort")) {
            crate::sys::leave(ABORTED);
        }
    }));
}

fn logs() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| Path::new(&home).join(if cfg!(target_os = "linux") { ".local/state/moonship/logs" } else { "Library/Logs/Moonship" }))
}

/// This process is the App in `bundle`: a panic that ends it from now on has
/// it opened again, and what the Keeper holds is there as it was.
pub fn opens_again(bundle: &Path) {
    let _ = RUNS.set((bundle.to_owned(), Instant::now()));
}

/// The same while it opens, where the system ends it: a library of it may fail at
/// what the App opens with, as at a name that it cannot draw, and no panic tells
/// of that. Once it has opened macOS asks the person whether to open it again.
pub fn opens_again_whatever_ends_it() {
    if let Some((bundle, _)) = RUNS.get()
        && let Err(why) = crate::again::leaves(bundle, &IN_FRONT)
    {
        eprintln!("moonship: nothing opens it again where the system ends it: {why}");
    }
}

/// Whether a person has a window of the App before them, or works in another
/// program: it comes back in front, or behind that one.
pub fn in_front(front: bool) {
    IN_FRONT.store(front, Ordering::Relaxed);
}

fn comes_back(ran: Duration, before: Option<Duration>) -> bool {
    ran >= RAN && before.is_none_or(|ago| ago >= BEFORE)
}

/// How long ago the last panic of a process of this role was.
fn last(logs: &Path, role: &str) -> Option<Duration> {
    let of = format!("-{role}-");
    let named = std::fs::read_dir(logs).ok()?.flatten().filter(|entry| entry.file_name().to_string_lossy().contains(&of));
    let at = named.filter_map(|entry| entry.metadata().ok()?.modified().ok()).max()?;
    Some(at.elapsed().unwrap_or_default())
}

/// Whether the App that begins now is one that came back.
pub fn came_back() -> bool {
    logs().and_then(|logs| last(&logs, "app")).is_some_and(|ago| ago < JUST)
}

fn said<'a>(info: &'a PanicHookInfo<'_>) -> &'a str {
    info.payload().downcast_ref::<&str>().copied().or_else(|| info.payload().downcast_ref::<String>().map(String::as_str)).unwrap_or("a panic that said nothing")
}

/// Whether this is what `print!` says once nobody reads what it prints:
/// EPIPE, which is 32 on a Mac and on Linux.
fn reader_left(said: &str) -> bool {
    said.starts_with("failed printing to std") && said.ends_with("(os error 32)")
}

fn write(logs: &Path, role: &str, info: &PanicHookInfo<'_>) -> std::io::Result<()> {
    let said = said(info);
    let at = info.location().map_or_else(|| "a place not known".to_owned(), |l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
    let backtrace = std::backtrace::Backtrace::force_capture();
    put(logs, role, std::process::id() as crate::sys::Pid, &format!("panicked at {at}:\n{said}\n\nbacktrace:\n{backtrace}"))
}

/// Keeps beside the reports what is known of process `pid`, which was `role` and
/// wrote none itself.
pub fn note(role: &str, pid: crate::sys::Pid, words: &str) {
    if let Some(logs) = logs() {
        let _ = put(&logs, role, pid, words);
    }
}

/// How long the system has to say where a process stands.
#[cfg(target_os = "macos")]
const LOOKS_AT: Duration = Duration::from_secs(5);

/// Where each thread of process `pid` stands, which does not answer any more, as
/// the system sees it from outside. It looks for a second.
#[cfg(target_os = "macos")]
pub fn stands(pid: crate::sys::Pid) -> String {
    let said = || {
        let logs = logs()?;
        std::fs::create_dir_all(&logs).ok()?;
        let to = logs.join(format!("{pid}.stands"));
        let none = std::process::Stdio::null;
        let mut looks = std::process::Command::new("/usr/bin/sample");
        let mut looks = looks.args([&pid.to_string(), "1", "-mayDie", "-file"]).arg(&to).stdin(none()).stdout(none()).stderr(none()).spawn().ok()?;
        let until = Instant::now() + LOOKS_AT;
        while looks.try_wait().is_ok_and(|ended| ended.is_none()) {
            if Instant::now() >= until {
                let _ = looks.kill();
                let _ = looks.wait();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let says = std::fs::read_to_string(&to).ok();
        let _ = std::fs::remove_file(&to);
        says
    };
    said().unwrap_or_else(|| "macOS did not say in time where it hangs.".into())
}

/// Puts a report into `logs`, named by when it came, to the millisecond, so
/// that names sort as reports came; then lets the oldest go past `KEPT`.
fn put(logs: &Path, role: &str, pid: crate::sys::Pid, words: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(logs)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let ((year, month, day), seconds) = (civil(now.as_secs() / 86_400), now.as_secs() % 86_400);
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let when = format!("{year:04}-{month:02}-{day:02} {hours:02}:{minutes:02}:{seconds:02}");
    let name = format!("{year:04}-{month:02}-{day:02}-{hours:02}{minutes:02}{seconds:02}.{:03}-{role}-{pid}.txt", now.subsec_millis());
    let report = format!("Moonship {} ({role}), process {pid}, {when} UTC\n{words}\n", version!());
    std::fs::write(logs.join(name), report)?;
    let mut reports: Vec<_> = std::fs::read_dir(logs)?.filter_map(Result::ok).map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|ext| ext == "txt")).collect();
    reports.sort();
    for old in &reports[..reports.len().saturating_sub(KEPT)] {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// What the newest report says of an App that ended in the last day: its own, or
/// that of macOS where that is the newer one, as of an App that the system ended.
/// Reads files.
pub fn newest() -> Option<String> {
    newest_of(&logs()?)
}

fn newest_of(logs: &Path) -> Option<String> {
    // The newest first.
    let of_a_day = |folder: &Path, is: fn(&str) -> bool| {
        let named = std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|entry| is(&entry.file_name().to_string_lossy()));
        let all = named.filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())));
        let mut all: Vec<(SystemTime, PathBuf)> = all.filter(|(at, _)| at.elapsed().unwrap_or_default() < Duration::from_secs(24 * 3600)).collect();
        all.sort_by(|one, other| other.cmp(one));
        all
    };
    let own = of_a_day(logs, |name| name.contains("-app-")).into_iter().next();
    let theirs = of_a_day(&logs.with_file_name("DiagnosticReports"), |name| name.to_ascii_lowercase().starts_with("moonship-") && name.ends_with(".ips"));
    let mut later = theirs.iter().take_while(|(later, _)| own.as_ref().is_none_or(|(at, _)| later > at));
    // Of one that wrote of its end itself macOS tells too, a moment later, and not
    // what it was that went wrong.
    let wrote = own.as_ref().and_then(|(_, path)| path.file_stem()?.to_str()?.rsplit('-').next()?.parse().ok());
    later.find_map(|(_, path)| macos_says(path, wrote)).or_else(|| std::fs::read_to_string(own?.1).ok())
}

/// What macOS keeps in `path` of an App that it ended: for what, and where that
/// was. The rest of it is long, and is found there. Nothing of process `but`, nor
/// of another part of Moonship: all of them are one program, by one name.
fn macos_says(path: &Path, but: Option<f64>) -> Option<String> {
    use crate::chat::js::J;
    let all = std::fs::read_to_string(path).ok()?;
    let told = J::parse(all.split_once('\n')?.1)?;
    // The system gives a role to what it opens as an app. What a program begins
    // has none, and so the Keeper, the Core and what runs in a Terminal have none.
    // Who began it says nothing: of the Keeper that is the same one as of the App.
    told.str("procRole").filter(|role| *role != "Unspecified")?;
    let pid = told.num("pid").filter(|pid| Some(*pid) != but)?;
    let of = |of: &str, key: &str| told.get(of).and_then(|of| of.str(key)).unwrap_or_default().to_owned();
    let at = told.num("faultingThread").and_then(|n| told.arr("threads").get(n as usize)).map_or(&[][..], |thread| thread.arr("frames"));
    let stood = at.iter().take(24).map(|frame| {
        let image = frame.num("imageIndex").and_then(|n| told.arr("usedImages").get(n as usize)).and_then(|image| image.str("name")).unwrap_or("?");
        let place = frame.str("symbol").map_or_else(|| format!("+{}", frame.num("imageOffset").unwrap_or_default()), str::to_owned);
        format!("  {image}  {place}\n")
    });
    Some(format!("macOS ended process {} at {}: {} {}, {}\nAll of its report is in {}\n{}", pid, told.str("captureTime").unwrap_or("a time not known"), of("exception", "type"), of("exception", "signal"), of("termination", "indicator"), crate::projects::tools::tilde(path), stood.collect::<String>()))
}

/// The year, month and day `days` after 1970-01-01, in the proleptic
/// Gregorian calendar (Howard Hinnant's `civil_from_days`).
pub fn civil(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(month <= 2), month, day)
}

/// Crashes this process if `MOONSHIP_CRASH` names its role, at once or, as in
/// `app@70`, after so many seconds: to see what a crash leaves behind, and
/// that the App opens again. Where `MOONSHIP_CRASH_BY` is `signal` it ends as
/// where a library of the system ends it, without a word.
pub fn if_asked(role: &str) {
    let Some(asked) = std::env::var_os("MOONSHIP_CRASH") else { return };
    let asked = asked.to_string_lossy();
    let (of, after) = asked.split_once('@').unwrap_or((&asked, ""));
    if of != role {
        return;
    }
    match after.parse() {
        Ok(seconds) => drop(std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds));
            crash();
        })),
        Err(_) => crash(),
    }
}

fn crash() {
    if std::env::var_os("MOONSHIP_CRASH_BY").is_some_and(|by| by == "signal") {
        std::process::abort();
    }
    panic!("a crash MOONSHIP_CRASH asked for");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_comes_back_after_a_panic_but_not_over_and_over() {
        let logs = std::env::temp_dir().join(format!("ms-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&logs);
        assert_eq!(last(&logs, "app"), None);
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("2026-12-31-000144.112-cli-41.txt"), "").unwrap();
        assert_eq!(last(&logs, "app"), None);
        std::fs::write(logs.join("2026-12-31-000145.112-app-42.txt"), "").unwrap();
        assert!(last(&logs, "app").is_some_and(|ago| ago < JUST));
        let _ = std::fs::remove_dir_all(&logs);

        let minutes = |of: u64| Duration::from_secs(of * 60);
        assert!(comes_back(minutes(5), None) && comes_back(minutes(5), Some(minutes(30))));
        assert!(!comes_back(Duration::from_secs(3), None), "it ends as it opens");
        assert!(!comes_back(minutes(5), Some(minutes(5))), "it came back five minutes ago");
    }

    /// An App that macOS ended wrote nothing, and what one before it wrote is not
    /// what somebody who helps asks for.
    #[test]
    fn of_an_app_that_macos_ended_its_report_is_told() {
        let folder = std::env::temp_dir().join(format!("ms-crash-told-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (logs, theirs) = (folder.join("Moonship"), folder.join("DiagnosticReports"));
        [&logs, &theirs].into_iter().for_each(|folder| std::fs::create_dir_all(folder).unwrap());
        assert_eq!(newest_of(&logs), None);
        let since = |path: &Path, seconds: u64| std::fs::File::options().write(true).open(path).unwrap().set_modified(SystemTime::now() - Duration::from_secs(seconds)).unwrap();
        let own = logs.join("2027-01-02-101112.000-app-41.txt");
        std::fs::write(&own, "Moonship 0.62.0 (app), process 41").unwrap();
        since(&own, 60);
        assert_eq!(newest_of(&logs).unwrap(), "Moonship 0.62.0 (app), process 41");
        let writes = |name: &str, pid: u32, role: &str| {
            let (report, to) = (r#"{"app_name":"moonship","bug_type":"309"}
{"pid":PID,ROLE"captureTime":"2027-01-02 10:12:12.5000 +0300","exception":{"type":"EXC_BAD_ACCESS","signal":"SIGSEGV"},"termination":{"indicator":"Segmentation fault: 11"},
"faultingThread":1,"threads":[{"frames":[]},{"frames":[{"imageOffset":4711,"symbol":"CTLineCreateWithAttributedString","imageIndex":1},{"imageOffset":815,"imageIndex":0}]}],"usedImages":[{"name":"moonship"},{"name":"CoreText"}]}"#, theirs.join(name));
            std::fs::write(&to, report.replace("PID", &pid.to_string()).replace("ROLE", role)).unwrap();
            to
        };
        // A Core that ended after it, as it stands in the reports of a Mac, and one
        // of which nobody can tell what it was.
        let other = writes("moonship-2027-01-02-101312.ips", 43, r#""procRole":"Unspecified","parentProc":"moonship","#);
        let unknown = writes("moonship-2027-01-02-101412.ips", 44, "");
        assert_eq!(newest_of(&logs).unwrap(), "Moonship 0.62.0 (app), process 41");
        // What macOS says of the very same end does not say what went wrong.
        let same = writes("moonship-2027-01-02-101115.ips", 41, r#""procRole":"Foreground","parentProc":"launchd","#);
        assert_eq!(newest_of(&logs).unwrap(), "Moonship 0.62.0 (app), process 41");
        let report = writes("moonship-2027-01-02-101212.ips", 42, r#""procRole":"Background","parentProc":"launchd","#);
        [(&same, 50), (&report, 30), (&other, 20), (&unknown, 10)].into_iter().for_each(|(path, ago)| since(path, ago));
        let told = newest_of(&logs).unwrap();
        for words in ["process 42", "EXC_BAD_ACCESS SIGSEGV, Segmentation fault: 11", "  CoreText  CTLineCreateWithAttributedString\n  moonship  +815\n", &report.display().to_string()] {
            assert!(told.contains(words), "{words}: {told}");
        }
        // Of one that ended after that the App wrote itself, and of one long ago
        // nobody asks.
        since(&report, 120);
        assert!(newest_of(&logs).unwrap().contains("process 41"));
        [&own, &same, &report].into_iter().for_each(|path| since(path, 25 * 3600));
        assert_eq!(newest_of(&logs), None);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
