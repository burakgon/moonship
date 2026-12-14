//! A request always starts on a fresh, terminal-bound stream. A lost
//! response after a save must never be interpreted as permission to retry.
use super::*;
use crate::wire::{self, Reader, Request, Writer};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
pub const REQUEST_LIMIT: usize = MAX + 8192;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    terminal: u32,
    folder: Key,
    source: Option<(Key, String)>,
    update: Option<(Key, String)>,
}
impl Call {
    pub fn list(terminal: u32, folder: &str) -> Self {
        Self {
            terminal,
            folder: sys::sha256(folder.as_bytes()),
            source: None,
            update: None,
        }
    }
    pub fn open(mut self, project: Key, path: &str) -> Self {
        self.source = Some((project, path.to_owned()));
        self.update = None;
        self
    }
    pub fn save(mut self, revision: Key, text: String) -> Self {
        self.update = Some((revision, text));
        self
    }
    pub fn write(&self, w: &mut Writer) {
        w.u32(self.terminal)
            .bytes(&self.folder)
            .u32(if self.update.is_some() {
                2
            } else {
                self.source.is_some() as u32
            });
        if let Some((key, path)) = &self.source {
            w.bytes(key).str(path);
        }
        if let Some((key, text)) = &self.update {
            w.bytes(key).str(text);
        }
    }
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        let terminal = r.u32()?;
        let folder = r.bytes()?.try_into().ok()?;
        let tag = r.u32()?;
        if tag > 2 || terminal == 0 {
            return None;
        }
        let mut call = Self {
            terminal,
            folder,
            source: None,
            update: None,
        };
        if tag > 0 {
            let key = r.bytes()?.try_into().ok()?;
            let path = r.str()?;
            if !name(&path) {
                return None;
            }
            call.source = Some((key, path))
        }
        if tag == 2 {
            let key = r.bytes()?.try_into().ok()?;
            let text = r.str()?;
            if !valid_text(&text) {
                return None;
            }
            call.update = Some((key, text))
        }
        Some(call)
    }
    pub(super) fn perform(&self, folder: &Path) -> Result<Answer> {
        let entries = catalog(folder)?;
        let Some((key, path)) = &self.source else {
            if self.update.is_some() {
                return Err(Issue::Changed);
            }
            return Ok(Answer::List(entries));
        };
        if entries.project != *key {
            return Err(Issue::Changed);
        }
        let entry = entries.open(path)?;
        if let Some((revision, text)) = &self.update {
            return entry.save(folder, *key, *revision, text).map(Answer::File);
        }
        Ok(Answer::File(entry.doc))
    }
}

pub(super) fn encode(answer: Result<Answer>) -> Vec<u8> {
    let mut w = Writer::default();
    match answer {
        Ok(Answer::List(l)) => w
            .tag(1)
            .str(&l.root)
            .bytes(&l.project)
            .u32(l.git as u32)
            .strs(&l.paths),
        Ok(Answer::File(d)) => w
            .tag(2)
            .str(&d.path)
            .bytes(&d.revision)
            .u32(d.editable as u32 | (d.crlf as u32) << 1)
            .str(&d.text),
        Err(e) => w.tag(0).u32(e as u32),
    }
    .finish()
}
pub(super) fn decode(bytes: &[u8], call: &Call) -> Option<Result<Answer>> {
    let mut r = Reader(bytes);
    let answer = match r.u8()? {
        0 => {
            use Issue::*;
            let code = r.u32()?;
            Err([
                Changed,
                Unsupported,
                Large,
                ProjectSize,
                Access,
                Conflict,
                Unknown,
                Busy,
                Offline,
                Update,
                Protected,
                Mixed,
            ]
            .into_iter()
            .find(|e| *e as u32 == code)?)
        }
        1 if call.source.is_none() => {
            let root = r.str()?;
            let project = r.bytes()?.try_into().ok()?;
            let git = match r.u32()? {
                0 => false,
                1 => true,
                _ => return None,
            };
            let mut paths = vec![];
            let count = r.u32()? as usize;
            if count > COUNT
                || root.len() > 4096
                || !root.starts_with('/')
                || root.chars().any(char::is_control)
            {
                return None;
            }
            let mut total = 0;
            for _ in 0..count {
                let p = r.str()?;
                total += p.len() + 1;
                if !name(&p)
                    || total > NAMES
                    || (!git && (p.starts_with('.') || p.contains('/')))
                    || paths.last().is_some_and(|last| last >= &p)
                {
                    return None;
                }
                paths.push(p);
            }
            Ok(Answer::List(Catalog {
                root,
                project,
                git,
                paths,
            }))
        }
        2 => {
            let path = r.str()?;
            let revision = r.bytes()?.try_into().ok()?;
            let flags = r.u32()?;
            let text = r.str()?;
            if path != call.source.as_ref()?.1
                || !name(&path)
                || flags > 3
                || !valid_text(&text)
                || call.update.as_ref().is_some_and(|(_, s)| s != &text)
            {
                return None;
            }
            Ok(Answer::File(Document {
                path,
                text,
                revision,
                editable: flags & 1 != 0,
                crlf: flags & 2 != 0,
            }))
        }
        _ => return None,
    };
    r.0.is_empty().then_some(answer)
}

fn local(mut core: UnixStream, call: Call) -> Result<Answer> {
    static ACTIVE: AtomicUsize = AtomicUsize::new(0);
    struct Permit;
    impl Drop for Permit {
        fn drop(&mut self) {
            ACTIVE.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let n = ACTIVE.fetch_add(1, Ordering::Relaxed);
    let _guard = Permit;
    if n >= 4 {
        return Err(Issue::Busy);
    }
    let folder = super::super::transport::terminal_folder(&mut core, call.terminal, call.folder)
        .map_err(|_| Issue::Changed)?;
    call.perform(Path::new(&folder))
}
pub fn serve(core: UnixStream, mut channel: UnixStream, call: Call) {
    let _ = std::thread::Builder::new()
        .name("project-file".into())
        .spawn(move || {
            let _ = channel.set_write_timeout(Some(Duration::from_secs(12)));
            let _ = wire::send(&mut channel, &encode(local(core, call)));
        });
}
pub fn run(mut stream: UnixStream, remote: bool, call: Call) -> Result<Answer> {
    if !remote {
        return local(stream, call);
    }
    let saving = call.update.is_some();
    let fail = if saving {
        Issue::Unknown
    } else {
        Issue::Update
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(40)))
        .map_err(|_| Issue::Offline)?;
    stream
        .set_write_timeout(Some(Duration::from_secs(12)))
        .map_err(|_| Issue::Offline)?;
    let bytes = Request::Document(Box::new(call.clone())).encode();
    if bytes.len() > REQUEST_LIMIT + 4 {
        return Err(Issue::Large);
    }
    wire::send(&mut stream, &bytes).map_err(|_| fail)?;
    let data = wire::receive(
        &mut stream,
        if call.source.is_some() {
            REQUEST_LIMIT
        } else {
            NAMES + 4 * COUNT + 8192
        },
    )
    .map_err(|_| fail)?;
    decode(&data, &call).ok_or(fail)?
}
