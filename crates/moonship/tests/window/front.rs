//! What stands between an App and its Core, which it finds where it looks for
//! that: everything passes, but the requests that a test holds back, or
//! answers itself.
use super::*;
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};

pub type Which = fn(&[u8]) -> bool;

#[derive(Clone)]
pub enum Rule {
    Passes,
    /// They wait for as long as this stands.
    Holds(Which),
    /// They are answered so, by the kind of an answer and its text.
    Answers(Which, u8, String),
}

/// The kinds of answers: that it was refused, which tabs are back, and a text,
/// as a list of projects is one.
pub const REFUSED: u8 = 4;
pub const RESTORED: u8 = 16;
pub const TEXT: u8 = 18;

/// What asks a Core which version it is, for the tabs of before, and for the
/// list of projects.
pub fn version(frame: &[u8]) -> bool {
    frame == [69]
}

pub fn restore(frame: &[u8]) -> bool {
    frame.first() == Some(&23)
}

pub fn list(frame: &[u8]) -> bool {
    frame.first() == Some(&56) && frame.ends_with(b"\x04\0\0\0list")
}

pub struct Front {
    pub run: PathBuf,
    rule: Arc<Mutex<(Rule, usize)>>,
}

impl Front {
    /// Before the Core of `ms`, which runs.
    pub fn new(ms: &Moonship, rule: Rule) -> Front {
        let run = ms.dir.join("front");
        fs::create_dir(&run).unwrap();
        mode(&run, 0o700);
        fs::copy(ms.dir.join("run/keeper.pid"), run.join("keeper.pid")).unwrap();
        let listener = UnixListener::bind(run.join("core.sock")).unwrap();
        listener.set_nonblocking(true).unwrap();
        let (real, rule) = (ms.dir.join("run/core.sock"), Arc::new(Mutex::new((rule, 0))));
        let rules = rule.clone();
        std::thread::spawn(move || {
            while real.exists() {
                let Ok((app, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                };
                let (real, rules) = (real.clone(), rules.clone());
                std::thread::spawn(move || {
                    let _ = pass(app, UnixStream::connect(real)?, &rules);
                    std::io::Result::Ok(())
                });
            }
        });
        Front { run, rule }
    }

    pub fn app(&self, ms: &Moonship) -> Command {
        let mut command = app(ms);
        command.env("MOONSHIP_RUNTIME_DIR", &self.run);
        command
    }

    pub fn is(&self, rule: Rule) {
        self.rule.lock().unwrap().0 = rule;
    }

    /// How many requests it held back or answered so far.
    pub fn met(&self) -> usize {
        self.rule.lock().unwrap().1
    }
}

fn pass(mut app: UnixStream, mut core: UnixStream, rules: &Mutex<(Rule, usize)>) -> std::io::Result<()> {
    app.set_nonblocking(false)?;
    let (mut from, mut to) = (core.try_clone()?, app.try_clone()?);
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut from, &mut to);
        let _ = to.shutdown(Shutdown::Both);
    });
    let passed = (|| -> std::io::Result<()> {
        loop {
            let mut length = [0; 4];
            app.read_exact(&mut length)?;
            let mut frame = vec![0; u32::from_le_bytes(length) as usize];
            app.read_exact(&mut frame)?;
            let mut met = false;
            loop {
                let mut rule = rules.lock().unwrap();
                let (now, count) = &mut *rule;
                let applies = matches!(now, Rule::Holds(which) | Rule::Answers(which, ..) if which(&frame));
                *count += usize::from(applies && !std::mem::replace(&mut met, applies));
                if !applies {
                    drop(rule);
                    core.write_all(&length)?;
                    core.write_all(&frame)?;
                    break;
                }
                if let Rule::Answers(_, tag, text) = now {
                    let size = text.len() as u32;
                    app.write_all(&[&(size + 5).to_le_bytes()[..], &[*tag], &size.to_le_bytes(), text.as_bytes()].concat())?;
                    break;
                }
                drop(rule);
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    })();
    let _ = core.shutdown(Shutdown::Both);
    passed
}
