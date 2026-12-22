//! What a crash leaves behind: a report of its own, in
//! `~/Library/Logs/Moonship`, which never leaves the Mac. macOS keeps a
//! report of every process that dies, but not what a panic said, nor where
//! in the source it was.

use std::panic::PanicHookInfo;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The most reports kept: past them the oldest go.
const KEPT: usize = 20;

/// What a shell says of a command that wrote to a reader that had gone:
/// 128 and SIGPIPE's number.
const READER_LEFT: i32 = 141;

/// From now on, a panic of this process, `role` as what it is, writes a
/// report before it goes on as it would. A command whose reader has had
/// enough (`moonship agents --json | head`) only ends: that is no crash.
pub fn report_panics(role: &'static str) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if role == "cli" && reader_left(said(info)) {
            std::process::exit(READER_LEFT);
        }
        if let Some(home) = std::env::var_os("HOME") {
            let _ = write(
                &Path::new(&home).join(if cfg!(target_os = "linux") { ".local/state/moonship/logs" } else { "Library/Logs/Moonship" }),
                role,
                info,
            );
        }
        previous(info);
    }));
}

fn said<'a>(info: &'a PanicHookInfo<'_>) -> &'a str {
    info.payload().downcast_ref::<&str>().copied().or_else(|| info.payload().downcast_ref::<String>().map(String::as_str)).unwrap_or("a panic that said nothing")
}

/// Whether this is what `print!` says once nobody reads what it prints:
/// EPIPE, which is 32 on a Mac and on Linux.
fn reader_left(said: &str) -> bool {
    said.starts_with("failed printing to std") && said.ends_with("(os error 32)")
}

/// Writes a report into `logs`, named by when the panic came, to the
/// millisecond, so that names sort as reports came; then lets the oldest
/// go past `KEPT`.
fn write(logs: &Path, role: &str, info: &PanicHookInfo<'_>) -> std::io::Result<()> {
    std::fs::create_dir_all(logs)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let ((year, month, day), seconds) = (civil(now.as_secs() / 86_400), now.as_secs() % 86_400);
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let when = format!("{year:04}-{month:02}-{day:02} {hours:02}:{minutes:02}:{seconds:02}");
    let pid = std::process::id();
    let name = format!("{year:04}-{month:02}-{day:02}-{hours:02}{minutes:02}{seconds:02}.{:03}-{role}-{pid}.txt", now.subsec_millis());
    let said = said(info);
    let at = info.location().map_or_else(|| "a place not known".to_owned(), |l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
    let backtrace = std::backtrace::Backtrace::force_capture();
    let report = format!("Moonship {} ({role}), process {pid}, {when} UTC\npanicked at {at}:\n{said}\n\nbacktrace:\n{backtrace}\n", env!("CARGO_PKG_VERSION"));
    std::fs::write(logs.join(name), report)?;
    let mut reports: Vec<_> = std::fs::read_dir(logs)?.filter_map(Result::ok).map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|ext| ext == "txt")).collect();
    reports.sort();
    for old in &reports[..reports.len().saturating_sub(KEPT)] {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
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

/// Crashes this process at once if `MOONSHIP_CRASH` names its role: to see
/// what a crash leaves behind.
pub fn if_asked(role: &str) {
    if std::env::var_os("MOONSHIP_CRASH").is_some_and(|asked| asked == role) {
        panic!("a crash MOONSHIP_CRASH asked for");
    }
}
