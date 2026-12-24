//! The Program Status Protocol (OSC 7501, revision 0.4): what a program
//! reports about its work, kept per terminal as records. Every rule and
//! limit below is the protocol's.

/// The most records a terminal keeps: the least the protocol allows. A
/// new record beyond it forgets the one updated longest ago.
pub const RECORDS_MAX: usize = 64;

/// What an Agent is doing right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Idle,
    Working,
    /// Waiting for the user.
    Blocked,
    /// Finished, its result not yet seen.
    Done,
    Error,
}

/// What a Blocked Agent waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Approval to act.
    Permission,
    /// An answer the user must type.
    Question,
    /// A login, token or credential.
    Auth,
}

/// One report, as the terminal keeps it: each report replaces its record.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Record {
    /// Empty for the root record; `/` separates a parent from its children.
    pub id: String,
    pub status: Status,
    /// Only for `Blocked`.
    pub kind: Option<Kind>,
    /// 0 to 100, only for `Working` and `Blocked`; absent when unknown.
    pub progress: Option<u8>,
    /// The program's stable name, such as `claude-code`.
    pub app: Option<String>,
    pub title: Option<String>,
    /// One line, which means nothing to the terminal.
    pub msg: Option<String>,
    /// Only for `Error`: that the program's plan stopped it, and is no
    /// failure, as the program tells it; it means nothing to the terminal.
    /// Moonship's own: a reader that does not know the key passes it by
    /// and shows the error as before.
    pub plan: Option<String>,
    /// Only for `Working`: that the program itself only starts, and works at
    /// nothing yet. Moonship's own, as `plan` is.
    pub starts: bool,
}

pub(crate) enum Report {
    Set(Record),
    /// Removes the record with this id and those beneath it; all of them
    /// for the root.
    Clear(String),
}

/// Reads the pairs of a report whose whole sequence, from OSC to ST, is
/// `len` bytes long: `None` when the protocol ignores or discards it.
pub(crate) fn parse(pairs: &[u8], len: usize) -> Option<Report> {
    if len > 4096 {
        return None;
    }
    let (mut state, mut id, mut kind, mut progress, mut app, mut title, mut msg, mut plan, mut starts) = (None, None, None, None, None, None, None, None, None);
    for pair in pairs.split(|&b| b == b':') {
        let Some(eq) = pair.iter().position(|&b| b == b'=') else { continue };
        let (key, value) = (pair[..eq].trim_ascii(), pair[eq + 1..].trim_ascii());
        if key.is_empty() || !key.iter().all(u8::is_ascii_lowercase) {
            continue;
        }
        if key.len() > 16 {
            return None;
        }
        if !value.iter().all(|&b| b.is_ascii_alphanumeric() || b"_.,+/=-".contains(&b)) {
            continue;
        }
        let slot = match key {
            b"state" => &mut state,
            b"id" => &mut id,
            b"kind" => &mut kind,
            b"progress" => &mut progress,
            b"app" => &mut app,
            b"title" => &mut title,
            b"msg" => &mut msg,
            b"plan" => &mut plan,
            b"starts" => &mut starts,
            _ => continue,
        };
        *slot = Some(value);
    }
    let status = match state? {
        b"idle" => Status::Idle,
        b"working" => Status::Working,
        b"blocked" => Status::Blocked,
        b"done" => Status::Done,
        b"error" => Status::Error,
        b"clear" => return valid_id(id).map(Report::Clear),
        _ => return None,
    };
    let id = valid_id(id)?;
    let app = match app {
        Some(app) if app.len() > 32 => return None,
        Some(app) if !app.is_empty() && app.iter().all(|&b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b)) => {
            Some(String::from_utf8_lossy(app).into_owned())
        }
        _ => None,
    };
    let record = Record {
        id,
        status,
        kind: kind.filter(|_| status == Status::Blocked).and_then(|kind| match kind {
            b"permission" => Some(Kind::Permission),
            b"question" => Some(Kind::Question),
            b"auth" => Some(Kind::Auth),
            _ => None,
        }),
        progress: progress
            .filter(|_| matches!(status, Status::Working | Status::Blocked))
            .filter(|p| !p.is_empty() && p.iter().all(u8::is_ascii_digit))
            .and_then(|p| std::str::from_utf8(p).ok()?.parse::<u8>().ok())
            .filter(|&p| p <= 100),
        app,
        title: text(title, 256, 192)?,
        msg: text(msg, 2732, MSG_MAX)?,
        plan: plan.filter(|plan| status == Status::Error && !plan.is_empty() && plan.len() <= PLAN_MAX).map(|plan| String::from_utf8_lossy(plan).into_owned()),
        starts: status == Status::Working && starts == Some(b"1"),
    };
    Some(Report::Set(record))
}

/// An id, or the root's for none: `None` when it is not a valid one.
fn valid_id(id: Option<&[u8]>) -> Option<String> {
    let Some(id) = id else { return Some(String::new()) };
    let segments = id.split(|&b| b == b'/');
    let valid = id.len() <= 128
        && segments.clone().count() <= 8
        && segments.into_iter().all(|s| {
            (1..=32).contains(&s.len()) && s.iter().all(|&b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
        });
    valid.then(|| String::from_utf8_lossy(id).into_owned())
}

/// The longest `plan` kept, in bytes.
const PLAN_MAX: usize = 128;

/// The longest message a program may give, in bytes.
pub(crate) const MSG_MAX: usize = 2048;

/// Decodes base64 text within its limits: `Some(None)` when absent, `None`
/// when the whole report must be discarded.
fn text(encoded: Option<&[u8]>, max_encoded: usize, max_decoded: usize) -> Option<Option<String>> {
    let Some(encoded) = encoded else { return Some(None) };
    if encoded.len() > max_encoded {
        return None;
    }
    let text = String::from_utf8(decode(encoded)?).ok()?;
    (text.len() <= max_decoded && !text.chars().any(char::is_control)).then_some(Some(text))
}

/// A message as a program gave it, if it is one: UTF-8 without control
/// characters, of at most `MSG_MAX` bytes.
pub(crate) fn checked(text: Vec<u8>) -> Option<String> {
    let text = String::from_utf8(text).ok()?;
    (text.len() <= MSG_MAX && !text.chars().any(char::is_control)).then_some(text)
}

/// Standard base64, padding optional.
pub(crate) fn decode(text: &[u8]) -> Option<Vec<u8>> {
    let text = text.strip_suffix(b"==").or_else(|| text.strip_suffix(b"=")).unwrap_or(text);
    if text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for &c in text {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6 | u32::from(value)) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

fn encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = u32::from(chunk[0]) << 16 | u32::from(*chunk.get(1).unwrap_or(&0)) << 8 | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Writes the report that recreates `record`.
pub(crate) fn write(out: &mut Vec<u8>, record: &Record) {
    let state = match record.status {
        Status::Idle => "idle",
        Status::Working => "working",
        Status::Blocked => "blocked",
        Status::Done => "done",
        Status::Error => "error",
    };
    let mut report = format!("\x1b]7501;state={state}");
    if !record.id.is_empty() {
        report += &format!(":id={}", record.id);
    }
    if let Some(kind) = record.kind {
        let kind = match kind {
            Kind::Permission => "permission",
            Kind::Question => "question",
            Kind::Auth => "auth",
        };
        report += &format!(":kind={kind}");
    }
    if let Some(progress) = record.progress {
        report += &format!(":progress={progress}");
    }
    if let Some(app) = &record.app {
        report += &format!(":app={app}");
    }
    if let Some(title) = &record.title {
        report += &format!(":title={}", encode(title.as_bytes()));
    }
    if let Some(msg) = &record.msg {
        report += &format!(":msg={}", encode(msg.as_bytes()));
    }
    if let Some(plan) = &record.plan {
        report += &format!(":plan={plan}");
    }
    if record.starts {
        report += ":starts=1";
    }
    out.extend_from_slice(report.as_bytes());
    out.extend_from_slice(b"\x1b\\");
}
