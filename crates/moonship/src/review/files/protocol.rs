//! A request always starts on a fresh, terminal-bound stream. A lost
//! response after a save must never be interpreted as permission to retry.
use super::*;
use crate::sys::Waits as _;
use crate::wire::{self, Reader, Request, Writer};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
pub const REQUEST_LIMIT: usize = MAX + 8192;

/// Whose files a call is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The folder a Terminal works in, as long as it is still that one.
    Terminal(u32, Key),
    /// A saved workspace's own, which needs no Terminal. A host that does
    /// not know it takes no call of Terminal 0.
    Workspace([u8; 16]),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    place: Place,
    source: Option<(Key, String)>,
    update: Option<(Key, String)>,
    /// A 0.29 call, with the key of the project it is about.
    act: Option<(Key, manage::Act)>,
}
impl Call {
    pub fn list(terminal: u32, folder: &str) -> Self {
        Self::of(Place::Terminal(terminal, sys::sha256(folder.as_bytes())))
    }
    /// None for the id of an older host, which is not its own.
    pub fn workspace(id: &str) -> Option<Self> {
        if !crate::projects::valid_id(id) {
            return None;
        }
        let mut bytes = [0; 16];
        for (byte, digits) in bytes.iter_mut().zip(id.as_bytes().as_chunks::<2>().0) {
            *byte = u8::from_str_radix(str::from_utf8(digits).ok()?, 16).ok()?;
        }
        Some(Self::of(Place::Workspace(bytes)))
    }
    fn of(place: Place) -> Self {
        Self {
            place,
            source: None,
            update: None,
            act: None,
        }
    }
    /// A 0.29 call about the project `project` of the call's folder.
    pub fn act(mut self, project: Key, act: manage::Act) -> Self {
        (self.source, self.update, self.act) = (None, None, Some((project, act)));
        self
    }
    pub fn acting(&self) -> Option<&manage::Act> {
        self.act.as_ref().map(|(_, act)| act)
    }
    pub fn open(mut self, project: Key, path: &str) -> Self {
        self.source = Some((project, path.to_owned()));
        self.update = None;
        self.act = None;
        self
    }
    pub fn save(mut self, revision: Key, text: String) -> Self {
        self.update = Some((revision, text));
        self
    }
    /// The same save, over the file as it is by `now`.
    pub fn over(mut self, now: Key) -> Self {
        if let Some((revision, _)) = &mut self.update {
            *revision = now;
        }
        if let Some((_, manage::Act::Save { revision, .. })) = &mut self.act {
            *revision = now;
        }
        self
    }
    pub fn write(&self, w: &mut Writer) {
        match &self.place {
            Place::Terminal(id, folder) => w.u32(*id).bytes(folder),
            Place::Workspace(id) => w.u32(0).bytes(id),
        };
        if let Some((key, act)) = &self.act {
            w.u32(3).bytes(key);
            act.write(w);
            return;
        }
        w.u32(if self.update.is_some() {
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
        let place = match r.u32()? {
            0 => Place::Workspace(r.bytes()?.try_into().ok()?),
            id => Place::Terminal(id, r.bytes()?.try_into().ok()?),
        };
        let tag = r.u32()?;
        if tag > 3 {
            return None;
        }
        let mut call = Self::of(place);
        if tag == 3 {
            let key = r.bytes()?.try_into().ok()?;
            call.act = Some((key, manage::Act::read(r)?));
            return Some(call);
        }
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
        if let Some((key, act)) = &self.act {
            return manage::perform(folder, *key, act);
        }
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
            return entry.save(folder, *key, *revision, text, false).map(Answer::File);
        }
        Ok(Answer::File(entry.doc))
    }
}

pub(super) fn encode(answer: Result<Answer>, call: &Call) -> Vec<u8> {
    let mut w = Writer::default();
    match answer {
        Ok(answer) if call.act.is_some() => {
            manage::encode(&answer, &mut w);
            &mut w
        }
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
        Ok(_) => w.tag(0).u32(Issue::Update as u32),
        Err(e) => w.tag(0).u32(e as u32),
    }
    .finish()
}
pub(super) fn decode(bytes: &[u8], call: &Call) -> Option<Result<Answer>> {
    let mut r = Reader(bytes);
    let answer = match r.u8()? {
        0 => {
            let code = r.u32()?;
            // Those of 0.29 come only for its calls.
            let known = if call.act.is_some() { Issue::ALL.len() } else { 12 };
            Err(Issue::ALL[..known].iter().copied().find(|e| *e as u32 == code)?)
        }
        tag if call.act.is_some() => Ok(manage::decode(tag, &mut r, &call.act.as_ref()?.1)?),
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
                ..Catalog::default()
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
                created: 0,
            }))
        }
        _ => return None,
    };
    r.0.is_empty().then_some(answer)
}

fn local(mut core: UnixStream, call: Call) -> Result<Answer> {
    // Reads that go on by themselves have permits of their own: those that
    // hang on a dead mount never take one that Open or Save needs; and Save
    // has its own, so that long changes or opens never make it wait.
    static FRONT: AtomicUsize = AtomicUsize::new(0);
    static BACK: AtomicUsize = AtomicUsize::new(0);
    static SAVE: AtomicUsize = AtomicUsize::new(0);
    struct Permit(&'static AtomicUsize);
    impl Drop for Permit {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let saving = call.update.is_some() || call.acting().is_some_and(|act| matches!(act, manage::Act::Save { .. }));
    let active = if saving {
        &SAVE
    } else if call.acting().is_some_and(manage::Act::background) {
        &BACK
    } else {
        &FRONT
    };
    let n = active.fetch_add(1, Ordering::Relaxed);
    let _guard = Permit(active);
    if n >= 4 {
        return Err(Issue::Busy);
    }
    let folder = match call.place {
        Place::Terminal(id, folder) => super::super::transport::terminal_folder(&mut core, id, folder).map_err(|_| Issue::Changed)?,
        Place::Workspace(id) => {
            let id: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
            crate::projects::saved_place(&mut core, &id).map_err(|_| Issue::Changed)?
        }
    };
    call.perform(Path::new(&folder))
}
pub fn serve(core: UnixStream, mut channel: UnixStream, call: Call) {
    let _ = std::thread::Builder::new()
        .name("project-file".into())
        .spawn(move || {
            let _ = channel.writes_within(Some(Duration::from_secs(12)));
            let answer = local(core, call.clone());
            let _ = wire::send(&mut channel, &encode(answer, &call));
        });
}
pub fn run(mut stream: UnixStream, remote: bool, call: Call) -> Result<Answer> {
    if !remote {
        return local(stream, call);
    }
    let saving = call.update.is_some() || call.acting().is_some_and(manage::Act::changes);
    let fail = if saving {
        Issue::Unknown
    } else {
        Issue::Update
    };
    stream
        .reads_within(Some(Duration::from_secs(40)))
        .map_err(|_| Issue::Offline)?;
    stream
        .writes_within(Some(Duration::from_secs(12)))
        .map_err(|_| Issue::Offline)?;
    let bytes = Request::Document(Box::new(call.clone())).encode();
    if bytes.len() > REQUEST_LIMIT + 4 {
        return Err(Issue::Large);
    }
    wire::send(&mut stream, &bytes).map_err(|_| fail)?;
    let data = wire::receive(
        &mut stream,
        if let Some(act) = call.acting() {
            act.most()
        } else if call.source.is_some() {
            REQUEST_LIMIT
        } else {
            NAMES + 4 * COUNT + 8192
        },
    )
    // No answer in time is a slow computer or disk, not an older Moonship;
    // of a change, it is not known whether it was made.
    .map_err(|e| if !saving && matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) { Issue::Slow } else { fail })?;
    decode(&data, &call).ok_or(fail)?
}
