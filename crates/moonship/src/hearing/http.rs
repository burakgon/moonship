//! Asking a service over HTTPS through the system's `curl`, as the update
//! does (`update.rs`): with the key and every value in curl's own settings
//! given on its standard input, never in its arguments, where any program
//! of the computer could read them.
//!
//! `run` gives the whole of what a service answered; `begin` gives an answer
//! as it comes, with its status and headers, whatever they are: a server of
//! tools may go on with one for as long as it likes.

use std::io::{self, BufRead, BufReader, Read, Write};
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

/// The system's own on macOS, whatever else is on the way there.
const CURL: &str = if cfg!(target_os = "macos") { "/usr/bin/curl" } else { "curl" };

/// Whether this computer has it.
pub fn has_curl() -> bool {
    if cfg!(target_os = "macos") { std::path::Path::new(CURL).is_file() } else { crate::agents::on_path(CURL) }
}

/// One request: where, its headers and the parts of its body, each a line
/// of curl's settings.
#[derive(Default)]
pub struct Call {
    lines: Vec<String>,
    pub seconds: u64,
    /// The most bytes an answer may have, where whoever answers is not to be
    /// trusted with this computer's memory: past them curl is ended.
    pub most: Option<usize>,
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
        let mut call = Call { lines: Vec::new(), seconds: 60, most: None };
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
        let mut child = Command::new(CURL)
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

    /// A body of JSON, as it is: never a file, whatever it begins with. It is
    /// sent at once: an older curl waits a second for leave to send a longer
    /// one.
    pub fn json(mut self, body: &str) -> Call {
        self.lines.push(format!("data-raw = {}", quoted(body)));
        self.header("Content-Type", "application/json").header("Expect", "")
    }

    /// Runs it: what the service answered, when it was a success.
    pub fn run(self) -> Result<Vec<u8>, Fault> {
        let mut child = self.curl(&[], self.seconds.max(5), "write-out = \"\\n%{http_code}\"\n").map_err(|e| Fault::Unreached(format!("curl: {e}")))?;
        // The status comes after the answer: a line end and three digits.
        let most = self.most.map(|most| most + "\n200".len());
        let wrote = answered(&mut child, most);
        let ended = child.wait();
        let (body, why) = wrote.map_err(|e| Fault::Unreached(format!("curl: {e}")))?;
        let Some(mut body) = body else { return Err(Fault::Garbled) };
        // The last line is the status curl was told to write.
        let cut = body.iter().rposition(|&b| b == b'\n').unwrap_or(0);
        let code: u16 = std::str::from_utf8(body.get(cut..).unwrap_or_default()).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        body.truncate(cut);
        if code == 0 || !ended.map_err(|e| Fault::Unreached(format!("curl: {e}")))?.success() {
            let why = String::from_utf8_lossy(&why).trim().trim_start_matches("curl: ").to_owned();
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

/// What curl wrote, and why it failed where it did; no answer where that is
/// longer than `most`, for which curl is ended there and then.
fn answered(child: &mut Child, most: Option<usize>) -> io::Result<(Option<Vec<u8>>, Vec<u8>)> {
    let (out, err) = (child.stdout.take(), child.stderr.take());
    std::thread::scope(|scope| {
        // Read beside the answer: curl would wait for room to write in.
        let why = scope.spawn(move || {
            let mut why = Vec::new();
            err.map(|mut err| err.read_to_end(&mut why)).transpose().map(|_| why)
        });
        let mut said = Vec::new();
        let read = match (out, most) {
            (Some(out), Some(most)) => out.take(most as u64 + 1).read_to_end(&mut said),
            (Some(mut out), None) => out.read_to_end(&mut said),
            (None, _) => Ok(0),
        };
        let long = most.is_some_and(|most| said.len() > most);
        if long || read.is_err() {
            let _ = child.kill();
        }
        let why = why.join().unwrap_or_else(|_| Ok(Vec::new()));
        read?;
        Ok(((!long).then_some(said), why?))
    })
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
pub mod tests {
    use super::*;
    use std::thread::JoinHandle;

    /// A service on this computer that takes one request and answers with
    /// `parts`, as many of them as are taken: its port, and how many bytes
    /// that were.
    pub fn service(parts: impl Iterator<Item = Vec<u8>> + Send + 'static) -> (u16, JoinHandle<usize>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let answers = move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = Vec::new();
            while !asked.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                asked.push(byte[0].to_ascii_lowercase());
            }
            let head = String::from_utf8(asked).unwrap();
            let length = head.lines().find_map(|line| line.strip_prefix("content-length: ")).map_or(0, |length| length.parse().unwrap());
            stream.read_exact(&mut vec![0; length]).unwrap();
            stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").unwrap();
            parts.take_while(|part| stream.write_all(part).is_ok()).map(|part| part.len()).sum()
        };
        (port, std::thread::spawn(answers))
    }

    /// The security kind: whoever answers cannot fill this computer's
    /// memory. One byte more than is taken, and curl is ended, however much
    /// is still to come.
    #[test]
    fn an_answer_longer_than_is_taken_is_none_and_ends_curl() {
        let ask = |most: Option<usize>, parts: usize, more: usize| {
            let (port, given) = service(std::iter::repeat_n(vec![b'0'; 4096], parts).chain([vec![b'0'; more]]));
            let mut call = Call::to(&format!("http://127.0.0.1:{port}/"));
            call.most = most;
            (call.run().map(|answer| answer.len()), given.join().unwrap())
        };
        assert_eq!(ask(Some(8192), 2, 0), (Ok(8192), 8192));
        assert_eq!(ask(Some(8192), 2, 1).0, Err(Fault::Garbled));
        // No limit, as for what was heard in a recording.
        assert_eq!(ask(None, 25, 7), (Ok(102_407), 102_407));
        let (answer, given) = ask(Some(64 << 10), 64 << 10, 0);
        assert_eq!(answer, Err(Fault::Garbled));
        assert!(given < 64 << 20, "{given} of 256 MiB were taken");
    }


    #[test]
    fn a_value_never_ends_its_line_in_curls_settings() {
        assert_eq!(quoted("Bearer sk-1\"\nurl = \"http://evil"), "\"Bearer sk-1\\\" url = \\\"http://evil\"");
        let call = Call::to("https://a.example/v1").header("Authorization", "Bearer k\ny").field("model", "@/etc/passwd");
        assert_eq!(call.lines.len(), 3);
        assert!(call.lines.iter().all(|line| !line.contains('\n')));
        assert!(call.lines[2].starts_with("form-string = "));
        let call = Call::to("https://a.example/v1").json("{\"a\":\"@/etc/passwd \\\"\\n\"}");
        assert_eq!(call.lines[1], "data-raw = \"{\\\"a\\\":\\\"@/etc/passwd \\\\\\\"\\\\n\\\"}\"");
    }
}
