//! Asking a service over HTTPS through the system's `curl`, as the update
//! does (`update.rs`): with the key and every value in curl's own settings
//! given on its standard input, never in its arguments, where any program
//! of the computer could read them.

use std::io::Write;
use std::process::{Command, Stdio};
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

    /// Runs it: what the service answered, when it was a success.
    pub fn run(self) -> Result<Vec<u8>, Fault> {
        let curl = if cfg!(target_os = "macos") { "/usr/bin/curl" } else { "curl" };
        let mut config = self.lines.join("\n");
        config.push_str("\nwrite-out = \"\\n%{http_code}\"\n");
        let mut child = Command::new(curl)
            .args(["--disable", "--globoff", "--silent", "--show-error", "--proto", "=https,http", "--connect-timeout", "10"])
            .arg("--max-time")
            .arg(self.seconds.max(5).to_string())
            .args(["--config", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Fault::Unreached(format!("curl: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(config.as_bytes());
        }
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

/// The message of an error a service answered with, as JSON or as text.
fn said(body: &[u8]) -> String {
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
