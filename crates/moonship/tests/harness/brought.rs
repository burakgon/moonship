//! Moonship brought up to date as a phone has it done: asked of a Core on its
//! own socket, and followed in what that keeps until it is over.
use super::patience::{PATIENCE, patience};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

/// What the Core in the folder `runtime` answers to words about its updates.
fn asked(mut core: UnixStream, words: &[&str]) -> String {
    let text = |of: &str| [&(of.len() as u32).to_le_bytes()[..], of.as_bytes()].concat();
    let words: Vec<u8> = [(words.len() as u32).to_le_bytes().to_vec()].into_iter().chain(words.iter().map(|word| text(word))).flatten().collect();
    core.set_read_timeout(Some(PATIENCE)).unwrap();
    core.write_all(&[&(1 + words.len() as u32).to_le_bytes()[..], &[131], &words].concat()).unwrap();
    let mut length = [0; 4];
    core.read_exact(&mut length).unwrap();
    let mut answer = vec![0; u32::from_le_bytes(length) as usize];
    core.read_exact(&mut answer).unwrap();
    let told = String::from_utf8_lossy(&answer[5..]).into_owned();
    assert_eq!(answer[0], 18, "{told}");
    told
}

/// Has the Core bring Moonship up to date, `more` said of it beside that,
/// and tells what became of it: while the Core is replaced, nobody answers.
pub fn brought(runtime: &Path, more: &str) -> String {
    let core = || UnixStream::connect(runtime.join("core.sock"));
    let told = asked(core().unwrap(), &["start", &format!(r#"{{"kind":"moonship","profile":"moonship","title":"Moonship"{more}}}"#)]);
    assert!(told.contains(r#""kind":"moonship""#), "{told}");
    let deadline = patience();
    loop {
        if let Ok(core) = core() {
            let told = asked(core, &["list"]);
            if ["done", "failed", "cut"].iter().any(|state| told.contains(&format!(r#""state":"{state}""#))) {
                return told;
            }
        }
        assert!(Instant::now() < deadline, "the update never ended");
        std::thread::sleep(Duration::from_millis(50));
    }
}
