//! Launchd begins what is to outlive the window on a Mac (`crate::apart`):
//! each of its jobs has a coalition of its own.
//!
//! It also is the way into the session of the person logged in at this Mac.
//! There are others in the background, as for each SSH connection, where the
//! login keychain is locked: Claude Code, which keeps its sign-in there, asks
//! to sign in again, and Git for a password. Programs are in their Keeper's
//! session for as long as it lives, so one that is started from the
//! background, as from another computer, goes into the person's own.
//!
//! The job is taken away again at once: nothing is installed, and nothing
//! starts with the Mac.

use crate::apart::{PATIENCE, ends_well};
use crate::runtime::Runtime;
use crate::sys;
use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How the name of every job begins, and that of its files.
const JOBS: &str = "com.bgnresearch.moonship.";

/// Begins a command by a job, and says whether it runs now: not where nobody
/// is logged in at the screen.
pub fn begin(runtime: &Runtime, exe: &Path, words: &[&str], log: &Path, name: &str) -> bool {
    clear(&runtime.dir, Duration::from_secs(60));
    let label = format!("{JOBS}{name}");
    let (told, file) = (runtime.dir.join(format!("{label}.begin")), runtime.dir.join(format!("{label}.plist")));
    let (person, until) = (format!("gui/{}", sys::uid()), Instant::now() + PATIENCE);
    let begun = write_private(&told, &Told::of_this(words).encode()).is_ok()
        && write_private(&file, job(&label, exe, &told, log, bundle(exe).as_deref()).as_bytes()).is_ok()
        && ends_well(launchctl(&["bootstrap", &person, &file.to_string_lossy()]), until);
    let _ = std::fs::remove_file(&file);
    // The job takes away what it was told once that runs, in a process of its
    // own which the job leaves be: with that the job is over.
    while begun && told.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    let runs = begun && !told.exists();
    let _ = std::fs::remove_file(&told);
    // Nobody waits for that: it goes on where this process ends.
    if let Ok(mut over) = launchctl(&["bootout", &format!("{person}/{label}")]) {
        let _ = std::thread::Builder::new().name("job".into()).spawn(move || over.wait());
    }
    runs
}

/// Takes away what a process that was ended in the middle of the above left
/// in `folder` longer than `age` ago: one of the files has its environment.
fn clear(folder: &Path, age: Duration) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let of_a_job = name.to_str().is_some_and(|name| name.starts_with(JOBS) && (name.ends_with(".begin") || name.ends_with(".plist")));
        if of_a_job && entry.metadata().and_then(|told| told.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|since| since >= age)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The identifier of the app `exe` is the program of, as the app's own file
/// tells it. A job names it, so that macOS takes what the job begins for that
/// app's where it asks the person, as for the network at home.
fn bundle(exe: &Path) -> Option<String> {
    let exe = exe.canonicalize().ok()?;
    let contents = exe.parent()?.parent().filter(|folder| folder.ends_with("Contents"))?;
    let told = std::fs::read_to_string(contents.join("Info.plist")).ok()?;
    let (_, after) = told.split_once("<key>CFBundleIdentifier</key>")?;
    Some(after.split_once("<string>")?.1.split_once("</string>")?.0.to_owned())
}

fn launchctl(words: &[&str]) -> io::Result<Child> {
    Command::new("/bin/launchctl").args(words).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

fn write_private(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let _ = std::fs::remove_file(file);
    std::fs::File::options().write(true).create_new(true).mode(0o600).open(file)?.write_all(bytes)
}

/// What a job is to begin, as it is told in a file that this user alone
/// reads: others on this Mac can look at a job, so none of it stands there.
#[derive(Debug, PartialEq)]
struct Told {
    words: Vec<OsString>,
    folder: PathBuf,
    /// All of it, in place of launchd's: what is begun is as this process's
    /// own would be. From the background only what says where things are:
    /// the session at the screen has its own SSH agent.
    whole: bool,
    environment: Vec<(OsString, OsString)>,
}

impl Told {
    fn of_this(words: &[&str]) -> Self {
        let whole = crate::login::at_the_screen();
        let environment = std::env::vars_os().filter(|(name, _)| if whole { !name.to_str().is_some_and(crate::core::foreign) } else { says_where(name) });
        Self {
            words: words.iter().map(OsString::from).collect(),
            folder: std::env::current_dir().unwrap_or_else(|_| "/".into()),
            whole,
            environment: environment.collect(),
        }
    }

    /// Each after another with the byte between them that none of them holds.
    fn encode(&self) -> Vec<u8> {
        let count = self.words.len().to_string();
        let mut all: Vec<&OsStr> = vec![OsStr::new(if self.whole { "whole" } else { "places" }), self.folder.as_os_str(), OsStr::new(&count)];
        all.extend(self.words.iter().map(OsString::as_os_str));
        all.extend(self.environment.iter().flat_map(|(name, value)| [name.as_os_str(), value.as_os_str()]));
        all.iter().map(|part| part.as_bytes()).collect::<Vec<_>>().join(&0)
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut parts = bytes.split(|byte| *byte == 0).map(|part| OsString::from_vec(part.to_vec()));
        let whole = parts.next()? == "whole";
        let folder = parts.next()?.into();
        let count = parts.next()?.to_str()?.parse().ok()?;
        let words: Vec<_> = parts.by_ref().take(count).collect();
        let rest: Vec<_> = parts.collect();
        let environment = rest.as_chunks::<2>().0.iter().map(|[name, value]| (name.clone(), value.clone())).collect();
        (words.len() == count && count > 0 && rest.len() % 2 == 0).then_some(Self { words, folder, whole, environment })
    }
}

/// What says where things are, and no secret.
fn says_where(name: &OsStr) -> bool {
    const PLACES: [&str; 7] = ["HOME", "PATH", "SHELL", "USER", "LOGNAME", "TMPDIR", "LANG"];
    name.to_str().is_some_and(|name| PLACES.contains(&name) || name.starts_with("LC_") || name.starts_with("MOONSHIP_"))
}

/// Begins what the file of a job tells, as a process of its own, which the job
/// leaves be, and takes the file away.
pub fn apart(args: &[&str]) -> io::Result<()> {
    let [file] = args else { return Err(io::Error::other("nothing to begin")) };
    let told = Told::decode(&std::fs::read(file)?).ok_or_else(|| io::Error::other("nothing to begin"))?;
    let mut command = Command::new(crate::beside::own()?);
    command.args(&told.words).stdin(Stdio::null());
    if told.folder.is_dir() {
        command.current_dir(&told.folder);
    }
    if told.whole {
        command.env_clear();
    }
    let begun = sys::detached(command.envs(told.environment))?;
    crate::apart::once_begun(begun, told.words[0].to_str().unwrap_or_default())?;
    std::fs::remove_file(file)
}

fn job(label: &str, exe: &Path, told: &Path, log: &Path, bundle: Option<&str>) -> String {
    let plain = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let [exe, told, log] = [exe, told, log].map(|path| plain(&path.to_string_lossy()));
    let of = bundle.map_or(String::new(), |bundle| format!("<key>AssociatedBundleIdentifiers</key><array><string>{bundle}</string></array>\n"));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{label}</string>
<key>ProgramArguments</key><array><string>{exe}</string><string>apart</string><string>{told}</string></array>
<key>StandardOutPath</key><string>{log}</string>
<key>StandardErrorPath</key><string>{log}</string>
<key>RunAtLoad</key><true/>
<key>AbandonProcessGroup</key><true/>
<key>ProcessType</key><string>Interactive</string>
{of}</dict></plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_names_a_file_and_nothing_of_what_that_tells() {
        let job = job("a.b", Path::new("/Users/ada & eve/moonship"), Path::new("/private/tmp/<r>/a.b.begin"), Path::new("/private/tmp/<r>/core.log"), Some("org.orbit"));
        let mut reader = Command::new("/usr/bin/plutil").args(["-convert", "json", "-r", "-o", "-", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        reader.stdin.take().unwrap().write_all(job.as_bytes()).unwrap();
        let read = String::from_utf8(reader.wait_with_output().unwrap().stdout).unwrap().replace("\\/", "/");
        for wanted in [r#""/Users/ada & eve/moonship""#, r#""apart""#, r#""/private/tmp/<r>/a.b.begin""#, r#""StandardErrorPath" : "/private/tmp/<r>/core.log""#, r#""AbandonProcessGroup" : true"#, r#""org.orbit""#] {
            assert!(read.contains(wanted), "{wanted} in {read}");
        }
        assert!(!read.contains("EnvironmentVariables"), "{read}");
    }

    /// The program of an app is told for that app's, through a link to it
    /// too, and one that lies elsewhere for nobody's.
    #[test]
    fn a_job_is_the_apps_whose_program_it_begins() {
        let folder = std::env::temp_dir().join(format!("ms-job-app-{}", std::process::id()));
        let contents = folder.join("Orbit.app/Contents");
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        let (exe, link, alone) = (contents.join("MacOS/moonship"), folder.join("linked"), folder.join("alone"));
        std::fs::write(&exe, "").unwrap();
        std::fs::write(&alone, "").unwrap();
        std::os::unix::fs::symlink(&exe, &link).unwrap();
        std::fs::write(contents.join("Info.plist"), "<dict>\n\t<key>CFBundleName</key>\n\t<string>Orbit</string>\n\t<key>CFBundleIdentifier</key>\n\t<string>org.orbit</string>\n</dict>").unwrap();
        assert_eq!([&exe, &link, &alone].map(|exe| bundle(exe)), [Some("org.orbit".to_owned()), Some("org.orbit".to_owned()), None]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// What one that was killed on the way left goes, a minute later, and
    /// nothing else in the folder does.
    #[test]
    fn the_files_of_a_job_that_was_cut_short_go_with_the_next_one() {
        let folder = std::env::temp_dir().join(format!("ms-job-left-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let names = [format!("{JOBS}keeper.1.0.begin"), format!("{JOBS}keeper.1.0.plist"), "keeper.pid".to_owned(), format!("{JOBS}log")];
        names.iter().for_each(|name| std::fs::write(folder.join(name), "").unwrap());
        let there = || names.iter().map(|name| folder.join(name).exists()).collect::<Vec<_>>();
        clear(&folder, Duration::from_secs(60));
        assert_eq!(there(), [true; 4]);
        clear(&folder, Duration::ZERO);
        assert_eq!(there(), [false, false, true, true]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_a_job_is_told_is_read_as_it_was_written_whatever_stands_in_it() {
        let pair = |name: &str, value: &[u8]| (OsString::from(name), OsString::from_vec(value.to_vec()));
        let told = Told {
            words: ["bridge", "supervise", "studio", "wanted"].map(OsString::from).to_vec(),
            folder: "/Users/ada & eve/a\nb".into(),
            whole: true,
            environment: vec![pair("PATH", b"/bin:/usr/bin"), pair("EMPTY", b""), pair("ODD", b"\xff=\n")],
        };
        assert_eq!(Told::decode(&told.encode()), Some(told));
        for broken in [&b""[..], b"whole\0/", b"whole\0/\x000", b"whole\0/\x002\0keeper", b"whole\0/\x001\0keeper\0PATH"] {
            assert_eq!(Told::decode(broken), None, "{broken:?}");
        }
        // From the background, no secret goes along, nor an agent of another
        // session.
        let goes = ["HOME", "LC_CTYPE", "MOONSHIP_RUNTIME_DIR", "SSH_AUTH_SOCK", "ANTHROPIC_API_KEY"].map(|name| says_where(OsStr::new(name)));
        assert_eq!(goes, [true, true, true, false, false]);
    }
}
