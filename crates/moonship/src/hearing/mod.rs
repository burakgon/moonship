//! Who hears what a person says, other than the Mac's own recognizer: a
//! service with a key of theirs, or a server of their own, given the whole
//! recording once they stop. What the window, another computer's Moonship
//! over the bridge, and a phone through its computer all use.
//!
//! A lab points every service at a stand-in on this computer with
//! `MOONSHIP_HEARING_AT=http://127.0.0.1:PORT`; nothing else is accepted
//! there.

pub mod http;
pub mod keys;
pub mod providers;

use crate::chat::js::J;
use http::{Call, Fault};
use providers::{Provider, Style};

/// The rate of a recording, in samples a second, mono.
pub const RATE: u32 = 16_000;

/// A recording as a WAV file: 16-bit samples, mono, at [`RATE`].
pub fn wav(pcm: &[i16]) -> Vec<u8> {
    let data = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + pcm.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&data.saturating_add(36).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for sample in pcm {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

/// The sound of such a recording.
pub fn pcm(wav: &[u8]) -> impl Iterator<Item = i16> + '_ {
    wav.get(44..).unwrap_or_default().as_chunks::<2>().0.iter().map(|sample| i16::from_le_bytes(*sample))
}

/// A lab's stand-in in place of every service: an address of this computer
/// alone.
fn stand_in() -> Option<String> {
    let at = std::env::var("MOONSHIP_HEARING_AT").ok()?;
    let at = providers::root(&at)?;
    let host = at.strip_prefix("http://")?.split(['/', ':']).next()?;
    matches!(host, "127.0.0.1" | "localhost").then_some(at)
}

/// Where a service is asked: its own address, a server's as the person
/// gave it, or a lab's stand-in.
pub fn base(provider: &Provider, server: &str) -> Option<String> {
    if let Some(at) = stand_in() {
        return Some(if provider.base.is_empty() { at } else { format!("{at}/{}", provider.id) });
    }
    if provider.base.is_empty() { providers::root(server) } else { Some(provider.base.to_owned()) }
}

/// A call to a service with its key, as each wants it.
fn signed(provider: &Provider, call: Call, key: Option<&str>) -> Call {
    match (provider.style, key) {
        (_, None) => call,
        (Style::ElevenLabs, Some(key)) => call.header("xi-api-key", key),
        (_, Some(key)) => {
            let call = call.header("Authorization", &format!("Bearer {key}"));
            if provider.style == Style::Json { call.header("X-Title", "Moonship") } else { call }
        }
    }
}

/// What was asked of a service: who hears, with which model, the
/// recording, and what helps it.
pub struct Ask<'a> {
    pub provider: &'a Provider,
    /// The address of the person's own server; empty for the others.
    pub server: &'a str,
    pub model: &'a str,
    /// A language as ISO 639-1 (`tr`), none for the model's own guess.
    pub language: Option<&'a str>,
    /// Names and words to expect.
    pub words: &'a [String],
    /// What is said is written in English: asked of a model that does
    /// ([`Provider::english`]), and of the person's own server.
    pub english: bool,
}

/// A file of ours for a moment, readable by us alone, gone when dropped.
struct Spare(std::path::PathBuf);

impl Spare {
    fn with(bytes: &[u8], ending: &str) -> Result<Spare, Fault> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("moonship-heard-{}-{n}.{ending}", std::process::id()));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|e| Fault::Unreached(e.to_string()))?;
        file.write_all(bytes).map_err(|e| Fault::Unreached(e.to_string()))?;
        Ok(Spare(path))
    }
}

impl Drop for Spare {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The words a service heard in a recording (a WAV of [`wav`]).
pub fn transcribe(ask: &Ask<'_>, recording: &[u8]) -> Result<String, Fault> {
    let provider = ask.provider;
    let base = base(provider, ask.server).ok_or(Fault::Missing)?;
    let key = key_of(provider, ask.server)?;
    if provider.needs_key && key.is_none() {
        return Err(Fault::Key);
    }
    let hint = ask.words.iter().take(40).cloned().collect::<Vec<_>>().join(", ");
    let (call, _spares) = match provider.style {
        Style::Json => {
            let mut body = J::obj().with("model", ask.model).with("input_audio", J::obj().with("data", base64(recording)).with("format", "wav")).with("temperature", 0.0);
            if let Some(language) = ask.language {
                body.set("language", language);
            }
            let spare = Spare::with(body.text().as_bytes(), "json")?;
            (Call::to(&format!("{base}/audio/transcriptions")).header("Content-Type", "application/json").body(&spare.0), vec![spare])
        }
        Style::Form => {
            let spare = Spare::with(recording, "wav")?;
            // Into English is an address of its own, which guesses the
            // language and takes none.
            let to = if ask.english { "translations" } else { "transcriptions" };
            let mut call = Call::to(&format!("{base}/audio/{to}")).file("file", &spare.0, "audio/wav").field("model", ask.model).field("response_format", "json").field("temperature", "0");
            if let Some(language) = ask.language.filter(|_| !ask.english) {
                call = call.field("language", language);
            }
            if !hint.is_empty() {
                call = call.field("prompt", &hint);
            }
            (call, vec![spare])
        }
        Style::ElevenLabs => {
            let spare = Spare::with(recording, "wav")?;
            let mut call = Call::to(&format!("{base}/speech-to-text")).file("file", &spare.0, "audio/wav").field("model_id", ask.model).field("tag_audio_events", "false");
            if let Some(language) = ask.language {
                call = call.field("language_code", language);
            }
            for term in ask.words.iter().filter(|t| t.len() <= 50 && t.split_whitespace().count() <= 5).take(40) {
                call = call.field("keyterms", term);
            }
            (call, vec![spare])
        }
        Style::Grok => {
            let spare = Spare::with(recording, "wav")?;
            let mut call = Call::to(&format!("{base}/stt")).file("file", &spare.0, "audio/wav").field("model", ask.model);
            if let Some(language) = ask.language {
                call = call.field("language", language);
            }
            (call, vec![spare])
        }
    };
    let mut call = signed(provider, call, key.as_deref());
    call.seconds = http::time_for(recording.len()).as_secs();
    let body = call.run()?;
    let json = J::parse(&String::from_utf8_lossy(&body)).ok_or(Fault::Garbled)?;
    let text = json.str("text").ok_or(Fault::Garbled)?;
    Ok(text.trim().to_owned())
}

/// The models a service lists now: those that hear, or those that write
/// where `writing`; each an id and a name.
pub fn models(provider: &Provider, server: &str, writing: bool) -> Result<Vec<(String, String)>, Fault> {
    let base = base(provider, server).ok_or(Fault::Missing)?;
    let key = key_of(provider, server)?;
    if provider.needs_key && key.is_none() {
        return Err(Fault::Key);
    }
    let path = match (provider.style, writing) {
        (Style::Json, false) => "models?output_modalities=transcription",
        (Style::ElevenLabs, _) => return Ok(provider.models.iter().map(|(id, name)| ((*id).to_owned(), (*name).to_owned())).collect()),
        _ => "models",
    };
    let mut call = signed(provider, Call::to(&format!("{base}/{path}")), key.as_deref());
    call.seconds = 20;
    let body = call.run()?;
    let json = J::parse(&String::from_utf8_lossy(&body)).ok_or(Fault::Garbled)?;
    let items = if json.get("data").is_some() { json.arr("data") } else { json.arr("models") };
    let mut out: Vec<(String, String)> = items
        .iter()
        .filter_map(|m| {
            let id = m.str("id").or_else(|| m.str("name"))?.trim_start_matches("models/").to_owned();
            let name = m.str("name").or_else(|| m.str("display_name")).map(|n| n.trim_start_matches("models/").to_owned()).unwrap_or_else(|| id.clone());
            Some((id, name))
        })
        .filter(|(id, _)| match (provider.style, writing) {
            (Style::Json, false) => true,
            (_, false) => provider.base.is_empty() || providers::hears(id),
            (_, true) => providers::writes(id),
        })
        .collect();
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    Ok(out)
}

/// A model of a service that writes, asked to answer `words` as `rules`
/// say: what it wrote, its wrappers taken off.
pub fn write(provider: &Provider, server: &str, model: &str, rules: &str, words: &str) -> Result<String, Fault> {
    let base = base(provider, server).ok_or(Fault::Missing)?;
    let key = key_of(provider, server)?;
    if provider.needs_key && key.is_none() {
        return Err(Fault::Key);
    }
    let messages = J::Arr(vec![J::obj().with("role", "system").with("content", rules), J::obj().with("role", "user").with("content", words)]);
    let body = J::obj().with("model", model).with("messages", messages).with("stream", false).with("temperature", 0.0);
    let spare = Spare::with(body.text().as_bytes(), "json")?;
    let mut call = signed(provider, Call::to(&format!("{base}/chat/completions")).header("Content-Type", "application/json").body(&spare.0), key.as_deref());
    call.seconds = 60;
    let answer = call.run()?;
    let json = J::parse(&String::from_utf8_lossy(&answer)).ok_or(Fault::Garbled)?;
    let first = json.arr("choices").first().and_then(|c| c.get("message")).ok_or(Fault::Garbled)?;
    let text = match first.get("content") {
        Some(J::Str(text)) => text.clone(),
        Some(J::Arr(parts)) => parts.iter().filter_map(|p| p.str("text")).collect(),
        _ => return Err(Fault::Garbled),
    };
    let text = unwrapped(&text);
    if text.is_empty() { Err(Fault::Garbled) } else { Ok(text) }
}

/// What a model wrote without what models wrap their answer in: a
/// thinking part, or one fenced block round the whole (the owner's
/// `clean_llm_output`).
fn unwrapped(text: &str) -> String {
    let mut t = text.trim();
    if t.starts_with("<think>")
        && let Some(end) = t.find("</think>")
    {
        t = t[end + "</think>".len()..].trim();
    }
    if t.len() > 6 && t.starts_with("```") && t.ends_with("```") {
        let inner = &t[3..t.len() - 3];
        let inner = match inner.find('\n') {
            Some(nl) if !inner[..nl].contains(' ') => &inner[nl + 1..],
            _ => inner,
        };
        return inner.trim().to_owned();
    }
    t.lines().map(str::trim_end).collect::<Vec<_>>().join("\n")
}

/// What a program in a Terminal is told it cannot do (`who`).
pub const CANNOT: &str = "choose who hears speech, give or forget its keys, or have speech heard";

/// The most a request about talking may carry: a recording of eight
/// minutes, and room for its header.
pub const MOST: usize = 16 << 20;

/// The rules a model tidies dictated words by, and writes them in English
/// where that is asked of it.
pub fn tidy_rules(english: bool) -> String {
    let keep = match english {
        true => "Write it in English: translate what is said in another language, and leave names, commands, paths and code as they are. Keep their meaning.",
        false => "Keep their words, their language and their meaning.",
    };
    format!("You tidy text a person dictated. Fix punctuation, capitals, numbers and lists; follow spoken corrections such as \"scratch that\"; leave out filler words and false starts. {keep} Add nothing, answer nothing, explain nothing: reply with the tidied text alone.")
}

/// A service ready here, with what it needs: its key, or for the person's
/// own server its address.
pub fn ready(provider: &Provider, server: &str) -> bool {
    if provider.base.is_empty() { providers::root(server).is_some() || stand_in().is_some() } else { !provider.needs_key || keys::has(provider.id) }
}

/// The key a service is sent: the person's own server's only for the
/// address it was given for.
fn key_of(provider: &Provider, server: &str) -> Result<Option<String>, Fault> {
    if provider.base.is_empty() {
        let item = keys::server_item().map_err(Fault::Keychain)?;
        Ok(providers::root(server).and_then(|at| item.and_then(|_| keys::server_key(&at))))
    } else {
        keys::read(provider.id).map_err(Fault::Keychain)
    }
}

/// Which services have a key here, and whether the own server's key was
/// given for another address: read beside the window, the keychain being
/// one that may ask the person.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keyed {
    pub ids: Vec<&'static str>,
    /// A key of the own server, given for an address the settings no
    /// longer name.
    pub moved: bool,
}

/// Reads which services have a key: slow, never on the window's thread.
pub fn keyed(server: &str) -> Result<Keyed, String> {
    let mut ids = Vec::new();
    for p in providers::ALL.iter().filter(|p| p.needs_key) {
        if keys::read(p.id)?.is_some() {
            ids.push(p.id);
        }
    }
    // The own server's key, kept with the address it was given for.
    let item = keys::server_item()?;
    let at = providers::root(server);
    let bound = at.as_deref().is_some_and(|at| keys::server_key(at).is_some());
    let moved = item.is_some() && !bound;
    if bound {
        ids.push(providers::CUSTOM.id);
    }
    Ok(Keyed { ids, moved })
}

/// Whether a service is ready, from what was read of the keys.
pub fn ready_with(provider: &Provider, server: &str, keyed: &Keyed) -> bool {
    if provider.base.is_empty() { providers::root(server).is_some() || stand_in().is_some() } else { !provider.needs_key || keyed.ids.contains(&provider.id) }
}

/// What this computer answers another about talking (`Request::Voice`):
/// the words of the wire's request and what came with it.
pub fn serve(words: &[String], payload: &[u8]) -> Result<String, String> {
    if payload.len() > MOST {
        return Err("That recording is longer than eight minutes.".into());
    }
    let settings = crate::settings::current();
    let choices = &settings.voice;
    let word = |i: usize| words.get(i).map(String::as_str).unwrap_or_default();
    let provider = |id: &str| providers::of(id).ok_or_else(|| format!("no service called {id}"));
    match word(0) {
        // Who can hear here: each service ready, with the model chosen
        // here first.
        "offers" => {
            let services: Vec<J> = providers::ALL
                .iter()
                .filter(|p| ready(p, &choices.server))
                .map(|p| {
                    let chosen = choices.model(p.id).unwrap_or_else(|| p.models.first().map(|(id, _)| (*id).to_owned()).unwrap_or_default());
                    let models: Vec<J> = std::iter::once(chosen.clone()).chain(p.models.iter().map(|(id, _)| (*id).to_owned()).filter(|id| *id != chosen)).map(J::from).collect();
                    J::obj().with("id", p.id).with("name", p.name).with("models", J::Arr(models))
                })
                .collect();
            // Its Whisper models, downloaded, where it has the program to
            // hear with them: heard there as one talks.
            let mut services = services;
            if let Some(models) = crate::hear::answer(&["models"]).ok().and_then(|text| J::parse(&text)).filter(|j| j.flag("helper")) {
                let ready: Vec<J> = models.arr("models").iter().filter(|m| m.str("state") == Some("ready")).filter_map(|m| m.str("id").map(J::from)).collect();
                if !ready.is_empty() {
                    services.push(J::obj().with("id", "model").with("name", "Whisper").with("models", J::Arr(ready)));
                }
            }
            Ok(J::obj().with("services", J::Arr(services)).text())
        }
        // `english` is heard too, and written in English (0.51).
        "hear" | "english" => {
            let p = provider(word(1))?;
            if payload.len() < 44 || payload.get(..4) != Some(b"RIFF") {
                return Err("that is no recording".into());
            }
            let language = Some(word(3)).filter(|l| !l.is_empty() && l.len() <= 3 && l.chars().all(|c| c.is_ascii_lowercase()));
            let own = choices.words_in("");
            let ask = Ask { provider: p, server: &choices.server, model: word(2), language, words: own.terms(), english: word(0) == "english" };
            transcribe(&ask, payload).map_err(|fault| fault.short())
        }
        "models" => {
            let p = provider(word(1))?;
            let listed = models(p, &choices.server, word(2) == "writing").map_err(|fault| fault.short())?;
            Ok(J::Arr(listed.into_iter().map(|(id, name)| J::obj().with("id", id).with("name", name)).collect()).text())
        }
        "key" => {
            let p = provider(word(2))?;
            match word(1) {
                "set" if p.base.is_empty() => {
                    let at = providers::root(&choices.server).ok_or("This computer has no address of your own server.")?;
                    keys::set_server(&at, std::str::from_utf8(payload).map_err(|_| "That is not a key.".to_owned())?).map(|()| "kept".to_owned())
                }
                "set" => keys::set(p.id, std::str::from_utf8(payload).map_err(|_| "That is not a key.".to_owned())?).map(|()| "kept".to_owned()),
                "remove" if p.base.is_empty() => keys::remove_server().map(|()| "removed".to_owned()),
                "remove" => keys::remove(p.id).map(|()| "removed".to_owned()),
                other => Err(format!("no key command {other}")),
            }
        }
        other => Err(format!("no voice command {other}")),
    }
}

/// Base64 as RFC 4648 has it, padded.
pub fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(DIGITS[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_is_a_whole_wav_and_its_base64_reads_back() {
        let made = wav(&[0, i16::MAX, i16::MIN]);
        assert_eq!(made.len(), 44 + 6);
        assert_eq!(&made[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes([made[40], made[41], made[42], made[43]]), 6);
        assert_eq!(pcm(&made).collect::<Vec<_>>(), [0, i16::MAX, i16::MIN]);
        // One that was cut off while it was written has what came of it.
        assert_eq!((pcm(&made[..47]).count(), pcm(&made[..20]).count()), (1, 0));
        for sample in [&b""[..], b"a", b"ab", b"abc", &made] {
            assert_eq!(crate::resume::base64(base64(sample).as_bytes()).as_deref(), Some(sample));
        }
    }
}
