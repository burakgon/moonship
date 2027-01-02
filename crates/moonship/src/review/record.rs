//! What is staged in a Terminal's folder, committed for a window or a phone
//! from before 0.17. It asks for the paths, then confirms that very state.
//! Resolve the terminal again for each request. Neither a path supplied by
//! the caller nor a retry after a lost reply may select another checkout.
use super::{ship, transport};
use crate::sys::Waits as _;
use crate::{
    sys,
    wire::{self, Reader, Request, Writer},
};
use std::{
    os::unix::net::UnixStream,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

#[cfg(test)]
mod tests;
pub const MESSAGE_LIMIT: usize = 8192;
pub const REQUEST_LIMIT: usize = MESSAGE_LIMIT + 96;
const REPLY_LIMIT: usize = 1 << 20;
const STALE: &str = "The staged files or checkout changed. Review the current changes again.";
#[cfg(test)]
const UNKNOWN: &str = "Git did not confirm this commit. Check History before trying again.";
#[cfg(test)]
const UNSUPPORTED: &str = "Cannot preview this commit. Check the connection and update Moonship on the host.";
const BUSY: &str = "Another Git operation is in progress. Wait for it to finish.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    terminal: u32,
    folder: [u8; 32],
    confirm: Option<([u8; 32], String)>,
}
impl Call {
    #[cfg(test)]
    pub fn preview(terminal: u32, folder: &str) -> Self {
        Self { terminal, folder: sys::sha256(folder.as_bytes()), confirm: None }
    }
    #[cfg(test)]
    pub fn confirm(mut self, token: [u8; 32], message: String) -> Self {
        self.confirm = Some((token, message));
        self
    }
    pub fn write(&self, w: &mut Writer) {
        w.u32(self.terminal).bytes(&self.folder).u32(u32::from(self.confirm.is_some()));
        if let Some((token, message)) = &self.confirm {
            w.bytes(token).str(message);
        }
    }
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        let terminal = r.u32()?;
        if terminal == 0 {
            return None;
        }
        let folder = r.bytes()?.try_into().ok()?;
        let confirm = match r.u32()? {
            0 => None,
            1 => Some((r.bytes()?.try_into().ok()?, r.str()?)),
            _ => return None,
        };
        Some(Self { terminal, folder, confirm })
    }
    fn token(&self, review: &ship::Commit) -> [u8; 32] {
        let mut input = Writer::default();
        input.tag(Request::RECORD_TAG).u32(self.terminal).bytes(&self.folder).bytes(&review.fingerprint());
        sys::sha256(&input.finish())
    }
}
#[derive(Debug)]
pub struct Preview {
    pub token: [u8; 32],
    pub branch: String,
    pub head: String,
    pub hooks: bool,
    pub signed: bool,
    pub paths: Vec<String>,
}
#[derive(Debug)]
pub enum Answer {
    Ready(Preview),
    Committed(String),
}
#[derive(Debug)]
pub struct Error {
    pub code: u32,
    pub message: String,
}
type Result<T> = std::result::Result<T, Error>;
fn error(code: u32, message: &str) -> Error {
    Error { code, message: message.to_owned() }
}

fn encode(answer: Result<Answer>) -> Vec<u8> {
    let mut w = Writer::default();
    match answer {
        Ok(Answer::Ready(p)) => w
            .tag(1)
            .bytes(&p.token)
            .str(&p.branch)
            .str(&p.head)
            .u32(u32::from(p.hooks) | u32::from(p.signed) << 1)
            .strs(&p.paths),
        Ok(Answer::Committed(message)) => w.tag(2).str(&message),
        Err(err) => w.tag(0).u32(err.code).str(&err.message),
    }
    .finish()
}

fn safe(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 4096
        && !s.chars().any(|c| c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
#[cfg(test)]
fn decode(bytes: &[u8], confirm: bool) -> Option<Result<Answer>> {
    let mut r = Reader(bytes);
    let answer = match r.u8()? {
        0 => {
            let code = r.u32()?;
            let message = r.str()?;
            if !(1..=5).contains(&code) || !safe(&message) {
                return None;
            }
            Err(Error { code, message })
        }
        1 if !confirm => {
            let token = r.bytes()?.try_into().ok()?;
            let branch = r.str()?;
            let head = r.str()?;
            let flags = r.u32()?;
            let count = r.u32()?;
            if flags > 3
                || !safe(&branch)
                || !(1..=10000).contains(&count)
                || !head.is_empty() && (!(7..=64).contains(&head.len()) || !head.bytes().all(|v| v.is_ascii_hexdigit()))
            {
                return None;
            }
            let mut paths = Vec::new();
            for _ in 0..count {
                let name = r.str()?;
                if !super::valid_path(&name) || !safe(&name) {
                    return None;
                }
                paths.push(name);
            }
            Ok(Answer::Ready(Preview { token, branch, head, hooks: flags & 1 != 0, signed: flags & 2 != 0, paths }))
        }
        2 if confirm => {
            let message = r.str()?;
            if !safe(&message) {
                return None;
            }
            Ok(Answer::Committed(message))
        }
        _ => return None,
    };
    r.0.is_empty().then_some(answer)
}

pub fn checkout(mut core: UnixStream, call: &Call) -> Result<String> {
    let folder = transport::terminal_folder(&mut core, call.terminal, call.folder).map_err(|_| error(1, STALE))?;
    let root = super::repository(Path::new(&folder)).map_err(|_| error(1, STALE))?;
    if !Path::new(&folder).starts_with(&root) || !safe(&root) {
        return Err(error(1, STALE));
    }
    Ok(root)
}

fn local(core: UnixStream, call: Call) -> Result<Answer> {
    static ACTIVE: AtomicUsize = AtomicUsize::new(0);
    static WRITER: Mutex<()> = Mutex::new(());
    struct Permit;
    impl Drop for Permit {
        fn drop(&mut self) {
            ACTIVE.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let n = ACTIVE.fetch_add(1, Ordering::Relaxed);
    let _permit = Permit;
    if n >= 4 {
        return Err(error(5, BUSY));
    }
    let _commit = if let Some((_, text)) = &call.confirm {
        if text.trim().is_empty() || text.contains('\0') || text.len() > MESSAGE_LIMIT {
            return Err(error(3, "Write a commit message of up to 8 KB."));
        }
        Some(WRITER.try_lock().map_err(|_| error(5, BUSY))?)
    } else {
        None
    };
    let root = checkout(core, &call)?;
    let review = ship::commit_preview(&root)
        .map_err(|msg| if call.confirm.is_some() { error(1, STALE) } else { error(2, msg) })?;
    if review.paths.len() > 10000
        || review.paths.iter().map(|p| p.len() + 4).sum::<usize>() + review.branch.len() + 128 > REPLY_LIMIT
    {
        return Err(error(2, "Too many staged paths to review. Commit a smaller group of files."));
    }
    let token = call.token(&review);
    if let Some((expected, message)) = call.confirm {
        if expected != token {
            return Err(error(1, STALE));
        }
        ship::commit(review, &message).map(Answer::Committed).map_err(|msg| error(4, msg))
    } else {
        Ok(Answer::Ready(Preview {
            token,
            branch: review.branch,
            head: review.head,
            hooks: review.hooks,
            signed: review.signed,
            paths: review.paths,
        }))
    }
}
pub fn serve(core: UnixStream, mut channel: UnixStream, call: Call) {
    let _ = std::thread::Builder::new().name("commit-staged".into()).spawn(move || {
        let _ = channel.writes_within(Some(Duration::from_secs(12)));
        let _ = wire::send(&mut channel, &encode(local(core, call)));
    });
}

/// As those windows ask. Once a confirmation is submitted there is no
/// automatic retry.
#[cfg(test)]
pub fn run(mut stream: UnixStream, remote: bool, call: Call) -> Result<Answer> {
    if !remote {
        return local(stream, call);
    }
    let confirm = call.confirm.is_some();
    let fail = || if confirm { error(4, UNKNOWN) } else { error(2, UNSUPPORTED) };
    let bytes = Request::Record(Box::new(call)).encode();
    if bytes.len() > REQUEST_LIMIT + 4 {
        return Err(error(3, "Write a shorter commit message."));
    }
    stream.writes_within(Some(Duration::from_secs(12))).map_err(|_| fail())?;
    stream.reads_within(Some(Duration::from_secs(if confirm { 90 } else { 30 }))).map_err(|_| fail())?;
    wire::send(&mut stream, &bytes).map_err(|_| fail())?;
    let bytes = wire::receive(&mut stream, REPLY_LIMIT).map_err(|_| fail())?;
    decode(&bytes, confirm).unwrap_or_else(|| Err(fail()))
}
