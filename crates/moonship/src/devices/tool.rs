//! Runs a program of the kits, for so long and no longer.
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Ran {
    pub fine: bool,
    pub out: Vec<u8>,
    pub err: String,
}

impl Ran {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).trim().to_owned()
    }
}

/// Runs `command` to its end, with `input` for its standard input.
pub fn run(command: &mut Command, input: Option<&[u8]>, within: Duration) -> Result<Ran, String> {
    let name = command.get_program().to_string_lossy().rsplit('/').next().unwrap_or_default().to_owned();
    command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|why| format!("{name} does not start: {why}"))?;
    let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let taken = std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = out.read_to_end(&mut all);
        all
    });
    let told = std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = err.read_to_end(&mut all);
        String::from_utf8_lossy(&all).into_owned()
    });
    if let Some(input) = input {
        let _ = child.stdin.take().unwrap().write_all(input);
    }
    let until = Instant::now() + within;
    let mut wait = Duration::from_millis(1);
    let ended = loop {
        match child.try_wait() {
            Ok(Some(ended)) => break ended,
            Ok(None) if Instant::now() < until => std::thread::sleep(wait),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{name} took longer than {} seconds.", within.as_secs()));
            }
        }
        wait = (wait * 2).min(Duration::from_millis(20));
    };
    Ok(Ran { fine: ended.success(), out: taken.join().unwrap_or_default(), err: told.join().unwrap_or_default() })
}

/// Begins `command` in a session of its own, which goes on after this
/// process, and says into `log` what it says.
pub fn leave(command: &mut Command, log: &std::path::Path) -> std::io::Result<std::process::Child> {
    let said = std::fs::File::create(log)?;
    command.stdin(Stdio::null()).stdout(said.try_clone()?).stderr(said);
    crate::cli::detached(command)
}

/// A new file that only this login may read.
pub fn private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?.write_all(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_given_its_input_and_ended_where_it_takes_too_long() {
        let said = run(&mut Command::new("/bin/cat"), Some(b"told"), Duration::from_secs(5)).unwrap();
        assert!(said.fine && said.text() == "told");
        let failed = run(Command::new("/bin/sh").args(["-c", "echo no >&2; exit 3"]), None, Duration::from_secs(5)).unwrap();
        assert!(!failed.fine && failed.err == "no\n");
        let began = Instant::now();
        assert!(run(Command::new("/bin/sleep").arg("20"), None, Duration::from_millis(80)).is_err());
        assert!(began.elapsed() < Duration::from_secs(5));
    }
}
