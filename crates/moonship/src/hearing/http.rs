//! Asking a service over HTTPS through the system's `curl`, as the update
//! does (`update.rs`): with the key and every value in curl's own settings
//! given on its standard input, never in its arguments, where any program
//! of the computer could read them.
//!
//! `run` gives the whole of what a service answered; `begin` gives an answer
//! as it comes, with its status and headers, whatever they are: a server of
//! tools may go on with one for as long as it likes.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::Duration;

/// Why a service did not answer with words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// The key was refused (401, 403).
    Key,
    /// The account has no credit left (402).
    Credit,
    /// The model or the address is not there (404).
    Missing,
    /// Too many asked at once (429).
    Busy,
    /// It could not be reached: no network, a wrong address, too slow.
    Unreached(String),
    /// It answered with an error of its own.
    Said(u16, String),
    /// It answered with something that is no answer.
    Garbled,
    /// The keychain did not give the key: why.
    Keychain(String),
}

impl Fault {
    /// What went wrong, after "could not hear it:".
    pub fn short(&self) -> String {
        match self {
            Fault::Key => "the key was refused".into(),
            Fault::Credit => "the account has no credit left".into(),
            Fault::Missing => "no such model, or the address is wrong".into(),
            Fault::Busy => "too busy now".into(),
            Fault::Unreached(why) => format!("not reached ({why})"),
            Fault::Said(code, why) if why.is_empty() => format!("it answered {code}"),
            Fault::Said(_, why) => why.trim_end_matches('.').to_owned(),
            Fault::Garbled => "it answered with no words".into(),
            Fault::Keychain(why) => why.trim_end_matches('.').to_owned(),
        }
    }
}

/// One request: where, its headers and the parts of its body, each a line
/// of curl's settings.
#[derive(Default)]
pub struct Call {
    lines: Vec<String>,
    pub seconds: u64,
}

/// A value as curl's settings quote it: backslashes and quotes escaped,
/// and no line ends.
fn quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Call {
    pub fn to(url: &str) -> Call {
        let mut call = Call { lines: Vec::new(), seconds: 60 };
        call.lines.push(format!("url = {}", quoted(url)));
        call
    }

    pub fn header(mut self, name: &str, value: &str) -> Call {
        self.lines.push(format!("header = {}", quoted(&format!("{name}: {value}"))));
        self
    }

    /// A field of a form, as text: never a file, whatever it begins with.
    pub fn field(mut self, name: &str, value: &str) -> Call {
        self.lines.push(format!("form-string = {}", quoted(&format!("{name}={value}"))));
        self
    }

    /// A file of a form.
    pub fn file(mut self, name: &str, path: &std::path::Path, kind: &str) -> Call {
        // A path with a quote or a semicolon could end the form's field:
        // the files sent are ours, in a folder of ours.
        let path = path.to_string_lossy().replace([';', '"', ','], "");
        self.lines.push(format!("form = {}", quoted(&format!("{name}=@{path};type={kind}"))));
        self
    }

    /// The body, from a file.
    pub fn body(mut self, path: &std::path::Path) -> Call {
        self.lines.push(format!("data-binary = {}", quoted(&format!("@{}", path.to_string_lossy()))));
        self
    }

    /// The body itself: JSON, whose lines end nowhere inside a word of it.
    pub fn text(mut self, body: &str) -> Call {
        self.lines.push(format!("data-raw = {}", quoted(body)));
        self
    }

    /// Asks in another way than for a page, or with a body for an answer to it.
    pub fn method(mut self, name: &str) -> Call {
        self.lines.push(format!("request = {}", quoted(name)));
        self
    }

    /// By way of `proxy`, but to the hosts that `not` names.
    pub fn through(mut self, proxy: &str, not: &str) -> Call {
        self.lines.push(format!("proxy = {}", quoted(proxy)));
        self.lines.push(format!("noproxy = {}", quoted(not)));
        self
    }

    /// curl begun with these settings, `more` of its own, and `seconds` at
    /// most for all of it.
    fn curl(&self, more: &[&str], seconds: u64, end: &str) -> std::io::Result<Child> {
        let curl = if cfg!(target_os = "macos") { "/usr/bin/curl" } else { "curl" };
        let mut child = Command::new(curl)
            .args(["--disable", "--globoff", "--silent", "--show-error", "--proto", "=https,http", "--connect-timeout", "10"])
            .args(more)
            .arg("--max-time")
            .arg(seconds.to_string())
            .args(["--config", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(format!("{}\n{end}", self.lines.join("\n")).as_bytes());
        }
        Ok(child)
    }

    /// Asks, and gives the answer once its head is there. It ends as it is
    /// dropped, and with `seconds`.
    pub fn begin(self) -> Result<Answer, NoAnswer> {
        let mut child = self.curl(&["--no-buffer", "--include", "--suppress-connect-headers"], self.seconds.max(1), "").map_err(|e| NoAnswer { code: 0, why: format!("curl: {e}") })?;
        let Some(out) = child.stdout.take() else { return Err(NoAnswer { code: 0, why: "curl: no answer".into() }) };
        let mut answer = Answer { child, body: BufReader::new(out), status: 0, headers: Vec::new() };
        // What comes before the answer itself has a head of its own.
        while answer.status < 200 {
            if answer.head().is_none() {
                return Err(answer.none());
            }
        }
        Ok(answer)
    }

    /// Runs it: what the service answered, when it was a success.
    pub fn run(self) -> Result<Vec<u8>, Fault> {
        let child = self.curl(&[], self.seconds.max(5), "write-out = \"\\n%{http_code}\"\n").map_err(|e| Fault::Unreached(format!("curl: {e}")))?;
        let out = child.wait_with_output().map_err(|e| Fault::Unreached(format!("curl: {e}")))?;
        let mut body = out.stdout;
        // The last line is the status curl was told to write.
        let cut = body.iter().rposition(|&b| b == b'\n').unwrap_or(0);
        let code: u16 = std::str::from_utf8(body.get(cut..).unwrap_or_default()).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        body.truncate(cut);
        if code == 0 || !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr).trim().trim_start_matches("curl: ").to_owned();
            return Err(Fault::Unreached(if why.is_empty() { "no answer".into() } else { why }));
        }
        match code {
            200..=299 => Ok(body),
            401 | 403 => Err(Fault::Key),
            402 => Err(Fault::Credit),
            404 => Err(Fault::Missing),
            429 => Err(Fault::Busy),
            code => Err(Fault::Said(code, said(&body))),
        }
    }
}

/// An answer as it comes.
pub struct Answer {
    child: Child,
    pub body: BufReader<ChildStdout>,
    pub status: u16,
    headers: Vec<(String, String)>,
}

/// Why no answer began: the number curl ends with, none where it did not
/// even begin, and its own words, which name the host and no more of the
/// address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoAnswer {
    pub code: i32,
    pub why: String,
}

impl Answer {
    /// The value of the header `name`.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    /// Reads one head; none where the answer ends before it does.
    fn head(&mut self) -> Option<()> {
        const MOST: u64 = 64 << 10;
        self.headers.clear();
        let mut lines = (&mut self.body).take(MOST);
        let mut line = Vec::new();
        let mut first = true;
        loop {
            line.clear();
            lines.read_until(b'\n', &mut line).ok()?;
            let text = String::from_utf8_lossy(line.strip_suffix(b"\n")?).trim_end().to_owned();
            if first {
                self.status = text.strip_prefix("HTTP/")?.split(' ').nth(1)?.parse().ok()?;
                first = false;
            } else if text.is_empty() {
                return Some(());
            } else if let Some((name, value)) = text.split_once(':') {
                self.headers.push((name.to_owned(), value.trim().to_owned()));
            }
        }
    }

    /// Why there is none, once curl has ended.
    fn none(mut self) -> NoAnswer {
        let mut why = String::new();
        if let Some(stderr) = self.child.stderr.take() {
            let _ = stderr.take(4096).read_to_string(&mut why);
        }
        let code = self.child.wait().ok().and_then(|status| status.code()).unwrap_or(0);
        // Before its words stands its name, with that number.
        let why = why.trim();
        let why = why.strip_prefix("curl: ").unwrap_or(why);
        let why = why.split_once(") ").filter(|(number, _)| number.starts_with('(')).map_or(why, |(_, why)| why);
        NoAnswer { code, why: why.to_owned() }
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The message of an error a service answered with, as JSON or as text.
pub fn said(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let json = crate::chat::js::J::parse(&text);
    let message = json.as_ref().and_then(|j| {
        j.get("error")
            .and_then(|e| e.str("message").map(str::to_owned).or_else(|| e.as_str().map(str::to_owned)))
            .or_else(|| j.str("message").map(str::to_owned))
            .or_else(|| j.str("detail").map(str::to_owned))
            .or_else(|| j.get("detail").and_then(|d| d.str("message")).map(str::to_owned))
    });
    let message = message.unwrap_or_else(|| text.chars().take(200).collect());
    message.trim().chars().take(300).collect()
}

/// How long a recording of this many bytes may take to be heard.
pub fn time_for(bytes: usize) -> Duration {
    Duration::from_secs(30 + bytes as u64 / 32_000 / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_never_ends_its_line_in_curls_settings() {
        assert_eq!(quoted("Bearer sk-1\"\nurl = \"http://evil"), "\"Bearer sk-1\\\" url = \\\"http://evil\"");
        let call = Call::to("https://a.example/v1").header("Authorization", "Bearer k\ny").field("model", "@/etc/passwd");
        assert_eq!(call.lines.len(), 3);
        assert!(call.lines.iter().all(|line| !line.contains('\n')));
        assert!(call.lines[2].starts_with("form-string = "));
    }
}
