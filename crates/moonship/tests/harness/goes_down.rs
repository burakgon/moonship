//! A computer that goes down the way a Mac does (ADR-0096), for the programs of
//! one test: its kernel says so, tells those that catch SIGTERM, the newest
//! first, waits for them for up to three seconds and kills all that is left.
use super::*;
use std::collections::BTreeMap;
use std::path::Path;

/// From the word of the kernel on nothing that Moonship keeps may change: what
/// is there then is what was there as the person went.
#[track_caller]
pub fn as_a_mac_does(ms: &Moonship) {
    let state = ms.dir.join("state");
    let before = settled(&state);
    let said = ms.dir.join("down");
    std::fs::write(&said, "").unwrap();
    let all = programs(ms);
    let told: Vec<String> = all.iter().filter(|pid| catches(pid)).cloned().collect();
    signal("-TERM", &told);
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until && told.iter().any(|pid| still_running(pid)) {
        std::thread::sleep(Duration::from_millis(10));
    }
    // A program that ends may leave others, as the shell after an agent.
    let all: Vec<String> = programs(ms).into_iter().chain(all).filter(|pid| still_running(pid)).collect();
    signal("-KILL", &all);
    let deadline = patience();
    while all.iter().any(|pid| still_running(pid)) {
        assert!(Instant::now() < deadline, "still running: {all:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
    let after = files(&state);
    let differs: Vec<&PathBuf> = before.keys().chain(after.keys()).filter(|file| before.get(*file) != after.get(*file)).collect();
    assert!(differs.is_empty(), "changed as the computer went down: {:#?}", differs.iter().map(|file| (file, before.get(*file).map(|was| shown(was)), after.get(*file).map(|is| shown(is)))).collect::<Vec<_>>());
    std::fs::remove_dir_all(ms.dir.join("run")).unwrap();
    std::fs::remove_file(said).unwrap();
}

/// What is kept, once it did not change for a while: what was told a moment ago
/// is written, and its flushed copy made.
#[track_caller]
fn settled(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let deadline = patience();
    let mut last = files(folder);
    loop {
        std::thread::sleep(Duration::from_millis(1500));
        let now = files(folder);
        if now == last {
            return now;
        }
        assert!(Instant::now() < deadline, "what is kept in {} changes on and on", folder.display());
        last = now;
    }
}

fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            found.extend(files(&entry.path()));
        } else if let Ok(bytes) = std::fs::read(entry.path()) {
            found.insert(entry.path(), bytes);
        }
    }
    found
}

/// The end of a file, where most of them grow.
fn shown(bytes: &[u8]) -> String {
    format!("{} bytes, …{}", bytes.len(), String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(600)..]))
}

/// The Keeper of this test and everything that runs below it, the newest first.
fn programs(ms: &Moonship) -> Vec<String> {
    let keeper: i32 = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap().trim().parse().unwrap();
    let all = Command::new("ps").args(["-axo", "pid=,ppid="]).output().unwrap();
    let all: Vec<(i32, i32)> = String::from_utf8(all.stdout).unwrap().lines()
        .filter_map(|line| { let (pid, above) = line.trim().split_once(char::is_whitespace)?; Some((pid.parse().ok()?, above.trim().parse().ok()?)) })
        .collect();
    let mut found = vec![keeper];
    let mut at = 0;
    while let Some(&above) = found.get(at) {
        found.extend(all.iter().filter(|(_, of)| *of == above).map(|(pid, _)| pid));
        at += 1;
    }
    found.sort_unstable();
    found.iter().rev().map(i32::to_string).collect()
}

fn signal(signal: &str, pids: &[String]) {
    if !pids.is_empty() {
        let _ = Command::new("kill").arg(signal).args(pids).stderr(Stdio::null()).status();
    }
}

/// Whether process `pid` has a handler for SIGTERM, as its kernel has it.
#[cfg(target_os = "linux")]
fn catches(pid: &str) -> bool {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let caught = status.lines().find_map(|line| line.strip_prefix("SigCgt:")).and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok());
    caught.is_some_and(|mask| mask >> 14 & 1 == 1)
}

#[cfg(target_os = "macos")]
fn catches(pid: &str) -> bool {
    unsafe extern "C" {
        fn sysctl(name: *const i32, len: u32, old: *mut u8, old_len: *mut usize, new: *const u8, new_len: usize) -> i32;
    }
    let name = [1, 14, 1, pid.parse().unwrap()]; // CTL_KERN, KERN_PROC, KERN_PROC_PID
    let mut process = [0u8; 648]; // a `struct kinfo_proc`
    let mut len = process.len();
    // SAFETY: the name is four numbers, and the buffer holds `len` bytes.
    let told = unsafe { sysctl(name.as_ptr(), 4, process.as_mut_ptr(), &mut len, std::ptr::null(), 0) };
    // `kp_proc.p_sigcatch`.
    told == 0 && len == process.len() && u32::from_ne_bytes(process[236..240].try_into().unwrap()) >> 14 & 1 == 1
}
