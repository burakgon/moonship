//! Speech heard on this computer by a Whisper model (ADR-0045): the
//! models a person may download, the folder they are kept in, their
//! downloads, and the helper program that hears with one (`listen`).
//!
//! Nothing here is kept in memory between calls but the helper: what is
//! downloaded, being downloaded, stopped or failed is read from the files
//! of the models' folder, so the window, a bridge's host and the command
//! line see the same state. The words of `answer` are those of
//! `Request::Hear` (target/parity/road-0300/w1/hear/WIRE.md).
use crate::chat::js::J;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// What a program in a Terminal is told it cannot do (`who::TABLE`).
pub const CANNOT: &str = "hear speech with a model or download one";

pub mod listen;
pub mod over;

pub use listen::{listen, Heard};
pub use over::serve;
#[allow(unused_imports)]
pub use over::{ask, Remote};
#[allow(unused_imports)]
pub use listen::Listening;

/// One Whisper model, as whisper.cpp publishes it on Hugging Face.
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    /// 99, or 1 for those that hear English alone.
    pub languages: u32,
    /// Whether it can turn speech of any language into English words.
    pub translate: bool,
}

/// The commit of `ggerganov/whisper.cpp` on Hugging Face every model is
/// fetched from, and its sizes and SHA-256 as its file records publish
/// them. A new model is a line here, read from the same records.
const MODELS_AT: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1";
pub const MODELS: &[Model] = &[
    Model { id: "large-v3-turbo", name: "Large v3 Turbo", about: "The best for most: 99 languages, quick on Apple silicon", file: "ggml-large-v3-turbo.bin", size: 1_624_555_275, sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69", languages: 99, translate: false },
    Model { id: "large-v3-turbo-smaller", name: "Large v3 Turbo, smaller", about: "Nearly as accurate in half the room", file: "ggml-large-v3-turbo-q8_0.bin", size: 874_188_075, sha256: "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1", languages: 99, translate: false },
    Model { id: "large-v3-turbo-smallest", name: "Large v3 Turbo, smallest", about: "A little less accurate, a third of the room", file: "ggml-large-v3-turbo-q5_0.bin", size: 574_041_195, sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2", languages: 99, translate: false },
    Model { id: "large-v3", name: "Large v3", about: "The most accurate, and the slowest", file: "ggml-large-v3.bin", size: 3_095_033_483, sha256: "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2", languages: 99, translate: true },
    Model { id: "medium", name: "Medium", about: "Good in many languages; slow on a processor alone", file: "ggml-medium.bin", size: 1_533_763_059, sha256: "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208", languages: 99, translate: true },
    Model { id: "medium.en", name: "Medium, English", about: "English only, more accurate than Small", file: "ggml-medium.en.bin", size: 1_533_774_781, sha256: "cc37e93478338ec7700281a7ac30a10128929eb8f427dda2e865faa8f6da4356", languages: 1, translate: false },
    Model { id: "small", name: "Small", about: "Quick, fair in many languages", file: "ggml-small.bin", size: 487_601_967, sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b", languages: 99, translate: true },
    Model { id: "small.en", name: "Small, English", about: "English only, quick", file: "ggml-small.en.bin", size: 487_614_201, sha256: "c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d", languages: 1, translate: false },
    Model { id: "base", name: "Base", about: "Very quick, for clear speech", file: "ggml-base.bin", size: 147_951_465, sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe", languages: 99, translate: true },
    Model { id: "base.en", name: "Base, English", about: "English only, very quick", file: "ggml-base.en.bin", size: 147_964_211, sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002", languages: 1, translate: false },
    Model { id: "tiny", name: "Tiny", about: "The quickest and least accurate", file: "ggml-tiny.bin", size: 77_691_713, sha256: "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21", languages: 99, translate: true },
    Model { id: "tiny.en", name: "Tiny, English", about: "English only, the quickest", file: "ggml-tiny.en.bin", size: 77_704_715, sha256: "921e4cf8686fdd993dcd081a5da5b6c365bfde1162e72b08d75ac75289920b1f", languages: 1, translate: false },
];

/// Silero, the silence detector, from `ggml-org/whisper-vad`: fetched
/// with the first model and kept as `silero.bin`.
pub const SILENCE: Model = Model {
    id: "silero",
    name: "Silence detector",
    about: "Silero, which keeps Whisper from hearing words in silence",
    file: "ggml-silero-v6.2.0.bin",
    size: 885_098,
    sha256: "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987",
    languages: 0,
    translate: false,
};
const SILENCE_AT: &str = "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b";

pub fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id).or(Some(&SILENCE).filter(|m| m.id == id))
}

fn url(model: &Model) -> String {
    let at = if model.id == SILENCE.id { SILENCE_AT } else { MODELS_AT };
    format!("{at}/{}", model.file)
}

/// Where the models are kept: `MOONSHIP_MODELS`, as tests say, or
/// `moonship/models` in the user's state folder, as `restore` is kept.
pub fn folder() -> Option<PathBuf> {
    folder_of(std::env::var_os("MOONSHIP_MODELS").as_deref(), std::env::var_os("XDG_STATE_HOME").as_deref(), std::env::var_os("HOME").as_deref())
}

pub(crate) fn folder_of(own: Option<&std::ffi::OsStr>, state: Option<&std::ffi::OsStr>, home: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    if let Some(path) = own.map(PathBuf::from).filter(|path| path.is_absolute()) {
        return Some(path);
    }
    let state = state.map(PathBuf::from).filter(|path| path.is_absolute());
    let state = state.or_else(|| home.map(PathBuf::from).filter(|home| home.is_absolute()).map(|home| home.join(".local/state")))?;
    Some(state.join("moonship").join("models"))
}

/// The files of one model in the folder.
struct Files {
    done: PathBuf,
    part: PathBuf,
    lock: PathBuf,
    /// Who holds the lock: "PID STARTED", written by the downloader once it
    /// holds it, whole or not at all.
    fetcher: PathBuf,
    error: PathBuf,
}

fn files(folder: &Path, model: &Model) -> Files {
    Files {
        done: folder.join(format!("{}.bin", model.id)),
        part: folder.join(format!("{}.bin.part", model.id)),
        lock: folder.join(format!("{}.fetch", model.id)),
        fetcher: folder.join(format!("{}.fetcher", model.id)),
        error: folder.join(format!("{}.error", model.id)),
    }
}

/// The path of a model that was downloaded whole.
pub fn path(model: &Model) -> Option<PathBuf> {
    let done = files(&folder()?, model).done;
    std::fs::metadata(&done).is_ok_and(|m| m.is_file() && m.len() == model.size).then_some(done)
}

/// Whether a downloader holds the model's lock now.
fn fetching(lock: &Path) -> bool {
    let Ok(file) = File::open(lock) else { return false };
    // A lock that can be taken is held by no one.
    !crate::sys::try_lock(&file).unwrap_or(true)
}

fn size_of(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

/// The helper program shipped with this Moonship: in a Mac's bundle,
/// `Contents/Helpers`; on Linux, beside the program. None where this
/// build has none.
pub fn helper() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MOONSHIP_HEAR").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_file()) {
        return Some(path);
    }
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let dir = exe.parent()?;
    [dir.join("../Helpers/moonship-hear"), dir.join("moonship-hear")].into_iter().find(|path| path.is_file())
}

/// Bytes free where the models go, as `df` tells it: asked only when a
/// download starts, never on every look.
fn free(folder: &Path) -> Option<u64> {
    // The folder may not be made yet: the nearest one that is.
    let there = folder.ancestors().find(|p| p.is_dir())?;
    let out = Command::new("df").arg("-Pk").arg(there).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let row = text.lines().nth(1)?;
    row.split_whitespace().nth(3)?.parse::<u64>().ok()?.checked_mul(1024)
}

/// What `Request::Hear` asks, but `listen`: JSON, or why not.
pub fn answer(words: &[&str]) -> Result<String, String> {
    let folder = folder().ok_or("Moonship cannot tell where this computer keeps its files: HOME is not set.")?;
    match words {
        ["models"] => Ok(models(&folder).text()),
        ["download", id] => download(&folder, id).map(|()| J::obj().with("started", true).text()),
        ["stop", id] => {
            let model = model(id).ok_or("No such model.")?;
            stop(&files(&folder, model), model.id);
            Ok(J::obj().with("stopped", true).text())
        }
        ["delete", id] => {
            let model = model(id).ok_or("No such model.")?;
            let f = files(&folder, model);
            stop(&f, model.id);
            listen::unload_if(&f.done);
            for path in [&f.done, &f.part, &f.error, &f.fetcher, &f.lock] {
                match std::fs::remove_file(path) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(format!("{} could not be deleted: {e}", path.display())),
                    _ => {}
                }
            }
            Ok(J::obj().with("deleted", true).text())
        }
        ["unload"] => {
            listen::unload();
            Ok(J::obj().with("unloaded", true).text())
        }
        _ => Err("moonship hear models | download ID | stop ID | delete ID | unload".into()),
    }
}

fn models(folder: &Path) -> J {
    let rows: Vec<J> = MODELS
        .iter()
        .enumerate()
        .map(|(at, m)| {
            let f = files(folder, m);
            let done = size_of(&f.done);
            let part = size_of(&f.part);
            let error = std::fs::read_to_string(&f.error).ok().map(|e| e.lines().next().unwrap_or_default().chars().take(300).collect::<String>()).unwrap_or_default();
            let (state, have) = if done == m.size {
                ("ready", done)
            } else if fetching(&f.lock) {
                ("downloading", part)
            } else if !error.is_empty() {
                ("failed", part)
            } else if part > 0 {
                ("stopped", part)
            } else {
                ("absent", 0)
            };
            J::obj()
                .with("id", m.id)
                .with("name", m.name)
                .with("about", m.about)
                .with("size", m.size)
                .with("languages", u64::from(m.languages))
                .with("translate", m.translate)
                .with("first", at == 0)
                .with("state", state)
                .with("have", have)
                .with("error", if state == "failed" { error } else { String::new() })
        })
        .collect();
    let (loaded, backend) = listen::loaded();
    J::obj()
        .with("version", 1u64)
        .with("folder", folder.to_string_lossy().into_owned())
        .with("free", free_cached(folder))
        .with("helper", helper().is_some())
        .with("loaded", loaded)
        .with("backend", backend)
        .with("models", rows)
}

/// `df`, at most once in ten seconds.
fn free_cached(folder: &Path) -> u64 {
    use std::sync::Mutex;
    use std::time::Instant;
    static LAST: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, bytes)) = *last
        && at.elapsed() < Duration::from_secs(10)
    {
        return bytes;
    }
    let bytes = free(folder).unwrap_or(0);
    *last = Some((Instant::now(), bytes));
    bytes
}

fn download(folder: &Path, id: &str) -> Result<(), String> {
    let model = model(id).filter(|m| m.id != SILENCE.id).ok_or("No such model.")?;
    if helper().is_none() {
        return Err("This Moonship has no program to hear with a model on this computer.".into());
    }
    let f = files(folder, model);
    if size_of(&f.done) == model.size {
        return Err(format!("{} is downloaded already.", model.name));
    }
    if fetching(&f.lock) {
        return Ok(());
    }
    std::fs::create_dir_all(folder).map_err(|e| format!("{} could not be made: {e}", folder.display()))?;
    let need = model.size.saturating_sub(size_of(&f.part)) + SILENCE.size;
    if let Some(free) = free(folder)
        && free < need + 256 * 1024 * 1024
    {
        return Err(format!("{} needs {} and this computer has {} free.", model.name, bytes(need), bytes(free)));
    }
    let program = crate::tasks::clock::program().or_else(|| std::env::current_exe().ok()).ok_or("Moonship cannot find its own program.")?;
    let mut command = Command::new(program);
    command.args(["hear", "fetch", model.id]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    crate::sys::detached(&mut command).map(drop).map_err(|e| format!("The download could not start: {e}"))
}

/// Ends the downloader of a model, and nothing else: only a process that
/// is the downloader of this very model by its arguments, that started when
/// its own record says, and that leads its own group, is signalled. A record
/// left by a run before, whose number the system has since given to
/// another program, names no one. Answers at once.
fn stop(f: &Files, id: &str) {
    if !fetching(&f.lock) {
        return;
    }
    if let Some(pid) = fetcher(&f.fetcher, id) {
        // Its group: curl, and the downloader itself.
        let _ = crate::sys::signal_group(pid, crate::sys::SIGTERM);
    }
}

/// The downloader the record names, if it is that very process now.
fn fetcher(record: &Path, id: &str) -> Option<crate::sys::Pid> {
    let text = std::fs::read_to_string(record).ok()?;
    let (pid, started) = text.trim().split_once(' ')?;
    let (pid, started) = (pid.parse::<crate::sys::Pid>().ok().filter(|pid| *pid > 1)?, started.parse::<u64>().ok()?);
    let process = crate::sys::process(pid)?;
    let arguments = crate::sys::arguments(pid);
    let ours = arguments.get(1..).is_some_and(|words| words == ["hear", "fetch", id]);
    (process.started == started && process.group == pid && ours).then_some(pid)
}

pub fn bytes(n: u64) -> String {
    match n {
        n if n >= 1_000_000_000 => format!("{:.2} GB", n as f64 / 1e9),
        n if n >= 1_000_000 => format!("{} MB", n / 1_000_000),
        n => format!("{} KB", n.div_ceil(1000)),
    }
}

/// `moonship hear fetch ID`: downloads a model and, the first time, the
/// silence detector; each to its part file, resumed where one stopped,
/// checked by its SHA-256 and only then given its name. It holds the
/// model's lock while it runs, with its process id in it.
pub fn fetch(id: &str) -> Result<(), String> {
    let folder = folder().ok_or("HOME is not set")?;
    let model = model(id).ok_or("No such model.")?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let f = files(&folder, model);
    let lock = File::options().create(true).truncate(false).write(true).open(&f.lock).map_err(|e| e.to_string())?;
    if !crate::sys::try_lock(&lock).map_err(|e| e.to_string())? {
        return Ok(());
    }
    // Who holds it, written to a file of this run's own and named into
    // place whole: a reader finds the record of this run or of none.
    let pid = std::process::id();
    let started = crate::sys::Pid::try_from(pid).ok().and_then(crate::sys::process).map_or(0, |p| p.started);
    let staged = folder.join(format!("{}.fetcher.{pid}", model.id));
    std::fs::write(&staged, format!("{pid} {started}")).and_then(|()| std::fs::rename(&staged, &f.fetcher)).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&f.error);
    let silence = files(&folder, &SILENCE);
    let result = get(&silence, &SILENCE).and_then(|()| get(&f, model));
    if let Err(why) = &result {
        let _ = std::fs::write(&f.error, why);
    }
    let _ = std::fs::remove_file(&f.fetcher);
    drop(lock);
    let _ = std::fs::remove_file(&f.lock);
    result
}

fn get(f: &Files, model: &Model) -> Result<(), String> {
    if size_of(&f.done) == model.size {
        return Ok(());
    }
    // A part longer than the file is not one of it.
    if size_of(&f.part) > model.size {
        let _ = std::fs::remove_file(&f.part);
    }
    if size_of(&f.part) < model.size {
        let status = Command::new("/usr/bin/curl")
            .args(["--disable", "--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https"])
            .args(["--retry", "3", "--connect-timeout", "20", "--speed-time", "60", "--speed-limit", "1024", "--continue-at", "-", "--output"])
            .arg(&f.part)
            .arg(url(model))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("curl could not start: {e}"))?;
        if !status.status.success() {
            let said = String::from_utf8_lossy(&status.stderr);
            let said = said.lines().next().unwrap_or("").trim_start_matches("curl: ").to_owned();
            return Err(format!("The download stopped: {said}. Download again to go on from where it stopped."));
        }
    }
    if size_of(&f.part) != model.size {
        return Err("The download ended short. Download again to go on from where it stopped.".into());
    }
    if !matches(&f.part, model.sha256)? {
        let _ = std::fs::remove_file(&f.part);
        return Err(format!("The file that came is not {}: it was thrown away. Download again.", model.name));
    }
    std::fs::rename(&f.part, &f.done).map_err(|e| e.to_string())
}

/// Whether the file's SHA-256 is `want`, by the system's own program.
pub(crate) fn matches(path: &Path, want: &str) -> Result<bool, String> {
    let (program, args): (&str, &[&str]) = if cfg!(target_os = "macos") { ("/usr/bin/shasum", &["-a", "256"]) } else { ("sha256sum", &[]) };
    let out = Command::new(program).args(args).arg(path).stdin(Stdio::null()).stderr(Stdio::null()).output().map_err(|e| format!("{program} could not start: {e}"))?;
    let mut said = String::new();
    out.stdout.as_slice().read_to_string(&mut said).map_err(|e| e.to_string())?;
    Ok(out.status.success() && said.split_whitespace().next() == Some(want))
}

/// `moonship hear …`.
pub fn run(args: &[&str]) -> Result<(), String> {
    match args {
        // Started by the window, the far end or `download`, detached from
        // every Terminal: judged as those are, so that a program in a
        // Terminal cannot start one itself.
        ["fetch", id] => {
            let who = crate::who::told(Some(std::process::id()));
            if !who.person() {
                return Err(who.refusal(CANNOT));
            }
            fetch(id)
        }
        [] | ["help" | "--help" | "-h"] => {
            println!("moonship hear models               the Whisper models of this computer, as JSON\nmoonship hear download ID          download one, in the background\nmoonship hear stop ID              stop a download; download again goes on\nmoonship hear delete ID            delete a model\nmoonship hear unload               let the model in use go now");
            Ok(())
        }
        words => {
            // Here as over a bridge, a program in a Terminal is refused.
            let who = crate::who::told(Some(std::process::id()));
            if !who.person() {
                return Err(who.refusal(CANNOT));
            }
            match words {
                ["try", id, wav] => try_wav(id, wav),
                words => answer(words).map(|text| println!("{text}")),
            }
        }
    }
}

/// `moonship hear try ID WAV`, for tests: a 16-bit 16 kHz WAV heard as a
/// microphone would give it, a tenth of a second at a time, each line said.
fn try_wav(id: &str, wav: &str) -> Result<(), String> {
    let bytes = std::fs::read(wav).map_err(|e| format!("{wav}: {e}"))?;
    let data = bytes.windows(4).position(|w| w == b"data").and_then(|at| bytes.get(at + 8..)).ok_or("not a WAV")?;
    let samples: Vec<f32> = data.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0).collect();
    let mut listening = listen(id, "auto", false)?;
    println!("{{\"backend\":\"{}\"}}", listen::backend());
    for piece in samples.chunks(1600) {
        listening.send(piece)?;
        std::thread::sleep(Duration::from_millis(100));
        while let Some(heard) = listening.next(Duration::ZERO) {
            println!("{heard:?}");
        }
    }
    listening.stop();
    while let Some(heard) = listening.next(Duration::from_secs(60)) {
        println!("{heard:?}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_models_folder_is_the_state_folders_and_never_a_relative_one() {
        let at = |own: Option<&str>, state: Option<&str>, home: Option<&str>| folder_of(own.map(std::ffi::OsStr::new), state.map(std::ffi::OsStr::new), home.map(std::ffi::OsStr::new));
        assert_eq!(at(None, None, Some("/home/dev")), Some(PathBuf::from("/home/dev/.local/state/moonship/models")));
        assert_eq!(at(None, Some("/s"), Some("/home/dev")), Some(PathBuf::from("/s/moonship/models")));
        assert_eq!(at(None, Some("rel"), Some("/home/dev")), Some(PathBuf::from("/home/dev/.local/state/moonship/models")));
        assert_eq!(at(Some("/t/m"), None, None), Some(PathBuf::from("/t/m")));
        assert_eq!(at(Some("rel"), None, Some("rel")), None);
    }

    #[test]
    fn every_model_names_a_file_its_size_and_its_hash() {
        for m in MODELS.iter().chain([&SILENCE]) {
            assert!(m.size > 0 && m.sha256.len() == 64 && m.sha256.bytes().all(|b| b.is_ascii_hexdigit()), "{}", m.id);
            assert!(m.file.starts_with("ggml-") && m.file.ends_with(".bin"), "{}", m.id);
            assert!(!m.id.contains(['/', ' ']), "{}", m.id);
        }
    }

    // A record left by a run before names a process the system has given
    // the number to since: stop signals no one but the downloader itself.
    #[test]
    fn stop_never_signals_a_process_that_is_not_this_models_downloader() {
        use std::os::unix::process::CommandExt;
        let dir = std::env::temp_dir().join(format!("ms-hear-stop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = files(&dir, &MODELS[0]);
        // A download runs: its lock is held, here by this test.
        let lock = File::options().create(true).truncate(false).write(true).open(&f.lock).unwrap();
        assert!(crate::sys::try_lock(&lock).unwrap());
        // A stranger that leads its own group, as a person's shell does.
        let mut stranger = Command::new("/bin/sleep").arg("30").process_group(0).spawn().unwrap();
        let pid = stranger.id() as crate::sys::Pid;
        let started = crate::sys::process(pid).unwrap().started;
        for record in [format!("{pid} {started}"), format!("{pid} {}", started + 1), format!("{pid}"), String::new()] {
            std::fs::write(&f.fetcher, &record).unwrap();
            stop(&f, MODELS[0].id);
            std::thread::sleep(Duration::from_millis(50));
            assert!(stranger.try_wait().unwrap().is_none(), "{record:?} ended a stranger");
        }
        // And the record of a downloader of another model is not this one's.
        assert_eq!(fetcher(&f.fetcher, "tiny"), None);
        let _ = stranger.kill();
        let _ = stranger.wait();
        drop(lock);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // A part file is never given a model's name until its hash is the one
    // the catalog pins: a wrong file is thrown away, a short one kept to
    // go on from.
    #[test]
    fn a_file_whose_hash_is_not_the_models_is_never_taken_for_it() {
        let dir = std::env::temp_dir().join(format!("ms-hear-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = Model { id: "t", name: "T", about: "", file: "ggml-t.bin", size: 3, sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", languages: 1, translate: false };
        let f = files(&dir, &fake);
        std::fs::write(&f.part, b"abd").unwrap();
        // Of the right size, so nothing is downloaded: the hash decides.
        assert!(get(&f, &fake).unwrap_err().contains("thrown away"));
        assert!(!f.part.exists() && !f.done.exists());
        std::fs::write(&f.part, b"abc").unwrap();
        get(&f, &fake).unwrap();
        assert!(f.done.exists() && !f.part.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
