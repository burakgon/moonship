//! The newest version each way of installing an agent would bring, asked
//! of the one address that tells it (FACTS §4.1) with `/usr/bin/curl`, as
//! Moonship fetches its own releases: https only, ten seconds, a megabyte
//! at most, and nothing sent but which answer is wanted.

use super::way::Source;
use crate::chat::js::J;
use std::io::Read;
use std::process::{Command, Stdio};

/// How long an address has to answer, in seconds.
const LIMIT: &str = "10";
/// The most an answer may be: Codex's channel is 58 KB.
const MOST: u64 = 1 << 20;

/// What stands in for the network in tests: a folder with a file for each
/// address, at its host and path (`registry.npmjs.org/@openai/codex/latest`),
/// read through curl as an address would be. Only a number shown changes
/// by it, never what an update installs: that is the agent's own updater's.
pub const STAND_IN: &str = "MOONSHIP_AGENT_RELEASES";

impl Source {
    /// The address that tells the newest version.
    pub fn address(&self) -> String {
        match self {
            Source::Claude(channel) => format!("https://downloads.claude.ai/claude-code-releases/{channel}"),
            Source::Codex => "https://releases.openai.com/codex/channels/latest".to_owned(),
            Source::Antigravity(system) => format!("https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{system}.json"),
            Source::Npm(package) => format!("https://registry.npmjs.org/{}/latest", package.replace('/', "%2f")),
            Source::Cask(name) => format!("https://formulae.brew.sh/api/cask/{name}.json"),
            Source::Formula(name) => format!("https://formulae.brew.sh/api/formula/{name}.json"),
        }
    }

    /// What kind of answer it is, as asked for.
    fn accepts(&self) -> &'static str {
        match self {
            Source::Claude(_) => "text/plain",
            _ => "application/json",
        }
    }

    /// The version an answer tells, as it writes it: Claude Code's is the
    /// whole of it, Codex's a tag with `rust-v` before it, npm's and
    /// Antigravity's a `version`, a cask's a `version` up to a comma, a
    /// formula's its stable version.
    pub fn version(&self, body: &str) -> Option<String> {
        let told = match self {
            Source::Claude(_) => body.trim().to_owned(),
            Source::Codex => J::parse(body)?.str("tag_name")?.strip_prefix("rust-v")?.to_owned(),
            Source::Antigravity(_) | Source::Npm(_) => J::parse(body)?.str("version")?.to_owned(),
            Source::Cask(_) => J::parse(body)?.str("version")?.split(',').next()?.to_owned(),
            Source::Formula(_) => J::parse(body)?.get("versions")?.str("stable")?.to_owned(),
        };
        // `latest` is a cask that follows whatever is newest: no version.
        let shaped = !told.is_empty() && told.len() <= 64 && told.starts_with(|c: char| c.is_ascii_digit()) && told.bytes().all(|b| b.is_ascii_alphanumeric() || b".-+_".contains(&b));
        shaped.then_some(told)
    }
}

/// The host of an address, as a person reads it in a sentence.
pub fn host(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest)
}

/// Asks `source` for the newest version, through `stand_in` where tests
/// give one. Blocks for ten seconds at most.
pub fn ask(source: &Source, stand_in: Option<&str>) -> Result<String, String> {
    let address = source.address();
    let host = host(&address);
    let body = fetch(&address, source.accepts(), stand_in)?;
    let body = String::from_utf8(body).map_err(|_| format!("{host} told no version."))?;
    source.version(&body).ok_or_else(|| format!("{host} told no version."))
}

/// GETs `address`, with nothing but `Accept: accepts` said of what is
/// wanted: no name of the program, no cookie, no file of curl's settings.
/// With a folder standing in for the network, the file there instead.
fn fetch(address: &str, accepts: &str, stand_in: Option<&str>) -> Result<Vec<u8>, String> {
    let host = host(address);
    let (url, protocols) = match stand_in {
        Some(folder) => (format!("file://{}/{}", folder.trim_end_matches('/'), address.split_once("://").map_or(address, |(_, rest)| rest)), "=file"),
        None => (address.to_owned(), "=https"),
    };
    let mut curl = Command::new("/usr/bin/curl")
        .args(["--disable", "--globoff", "--fail", "--silent", "--location", "--proto", protocols, "--proto-redir", "=https"])
        .args(["--max-time", LIMIT, "--max-filesize", &MOST.to_string(), "--user-agent", ""])
        .arg("--header")
        .arg(format!("Accept: {accepts}"))
        .arg("--url")
        .arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Moonship could not ask {host} ({e})."))?;
    let mut body = Vec::new();
    let read = curl.stdout.take().map(|out| out.take(MOST + 1).read_to_end(&mut body));
    let status = curl.wait().map_err(|e| format!("Moonship could not ask {host} ({e})."))?;
    match status.code() {
        Some(0) if body.len() as u64 <= MOST && read.is_some_and(|read| read.is_ok()) => Ok(body),
        Some(0) | Some(63) => Err(format!("{host} said too much.")),
        Some(28) => Err(format!("{host} did not answer within {LIMIT} seconds.")),
        Some(22) => Err(format!("{host} answered with an error.")),
        Some(37) => Err(format!("{host} has no answer here.")),
        _ => Err(format!("{host} could not be reached.")),
    }
}
