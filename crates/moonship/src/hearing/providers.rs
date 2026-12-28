//! The services that hear a recording with a key of the person's, and a
//! server of their own: where each is, how it takes the sound, and the
//! models it is known for. The owner's desktop app's list
//! (`opendictate-desktop/src-tauri/src/providers.rs`, `src/lib/catalog.ts`),
//! with ElevenLabs and Grok as T3 Code reaches them
//! (`t3:apps/server/src/speech/CloudSpeech.ts`).

/// How a service takes a recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// `POST {base}/audio/transcriptions`, a form with `file` and `model`.
    Form,
    /// OpenRouter's: the same path, JSON with the sound in base64.
    Json,
    /// ElevenLabs': `POST {base}/speech-to-text` with `model_id`, its key in
    /// `xi-api-key`.
    ElevenLabs,
    /// xAI's: `POST {base}/stt`.
    Grok,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    /// Its word in the settings file and on the wire.
    pub id: &'static str,
    pub name: &'static str,
    /// What it is, in a few words, under its name.
    pub line: &'static str,
    pub base: &'static str,
    pub style: Style,
    /// Where a person makes a key; none for their own server.
    pub key_page: &'static str,
    /// How a key of it begins, for the field to show.
    pub key_shape: &'static str,
    pub needs_key: bool,
    /// The models it is known to hear with, the first the one it starts
    /// with: an id and its name.
    pub models: &'static [(&'static str, &'static str)],
    /// Those of its models that write English of what they hear in any
    /// language, asked at `{base}/audio/translations`.
    pub english: &'static [&'static str],
    /// Whether it has models that write: to tidy what was heard; and those
    /// it is known for, the fastest first.
    pub writes: bool,
    pub writers: &'static [(&'static str, &'static str)],
}

pub const OPENROUTER: Provider = Provider {
    id: "openrouter",
    name: "OpenRouter",
    line: "Every model, one key",
    base: "https://openrouter.ai/api/v1",
    style: Style::Json,
    key_page: "https://openrouter.ai/keys",
    key_shape: "sk-or-v1-…",
    needs_key: true,
    models: &[
        ("openai/gpt-transcribe", "GPT Transcribe"),
        ("openai/gpt-4o-mini-transcribe", "GPT-4o mini Transcribe"),
        ("mistralai/voxtral-mini-transcribe-3-0", "Voxtral Mini Transcribe 3"),
        ("openai/whisper-large-v3-turbo", "Whisper Large v3 Turbo"),
        ("elevenlabs/scribe-v2", "ElevenLabs Scribe v2"),
        ("microsoft/mai-transcribe-2", "MAI-Transcribe 2"),
        ("google/gemini-3.5-transcribe", "Gemini 3.5 Transcribe"),
        ("deepgram/nova-3", "Deepgram Nova-3"),
        ("nvidia/parakeet-tdt-0.6b-v3", "NVIDIA Parakeet TDT v3"),
    ],
    english: &[],
    writes: true,
    writers: &[("anthropic/claude-haiku-5.5", "Claude Haiku 5.5"), ("openai/gpt-6-luna", "GPT-6 Luna"), ("google/gemini-3.5-flash-lite", "Gemini 3.5 Flash Lite")],
};

pub const OPENAI: Provider = Provider {
    id: "openai",
    name: "OpenAI",
    line: "GPT Transcribe and Whisper",
    base: "https://api.openai.com/v1",
    style: Style::Form,
    key_page: "https://platform.openai.com/api-keys",
    key_shape: "sk-…",
    needs_key: true,
    models: &[("gpt-transcribe", "GPT Transcribe"), ("gpt-4o-mini-transcribe", "GPT-4o mini Transcribe"), ("whisper-1", "Whisper")],
    english: &["whisper-1"],
    writes: true,
    writers: &[("gpt-6-luna", "GPT-6 Luna"), ("gpt-6.1-terra", "GPT-6.1 Terra")],
};

pub const GROQ: Provider = Provider {
    id: "groq",
    name: "Groq",
    line: "Whisper, the fastest",
    base: "https://api.groq.com/openai/v1",
    style: Style::Form,
    key_page: "https://console.groq.com/keys",
    key_shape: "gsk_…",
    needs_key: true,
    models: &[("whisper-large-v3-turbo", "Whisper Large v3 Turbo"), ("whisper-large-v3", "Whisper Large v3")],
    english: &["whisper-large-v3"],
    writes: true,
    writers: &[],
};

pub const MISTRAL: Provider = Provider {
    id: "mistral",
    name: "Mistral",
    line: "Voxtral",
    base: "https://api.mistral.ai/v1",
    style: Style::Form,
    key_page: "https://console.mistral.ai/api-keys",
    key_shape: "",
    needs_key: true,
    models: &[("voxtral-mini-latest", "Voxtral Mini")],
    english: &[],
    writes: true,
    writers: &[("mistral-small-latest", "Mistral Small"), ("mistral-large-latest", "Mistral Large")],
};

pub const ELEVENLABS: Provider = Provider {
    id: "elevenlabs",
    name: "ElevenLabs",
    line: "Scribe",
    base: "https://api.elevenlabs.io/v1",
    style: Style::ElevenLabs,
    key_page: "https://elevenlabs.io/app/settings/api-keys",
    key_shape: "sk_…",
    needs_key: true,
    models: &[("scribe_v3", "Scribe v3"), ("scribe_v2", "Scribe v2"), ("scribe_v1", "Scribe v1")],
    english: &[],
    writes: false,
    writers: &[],
};

pub const GROK: Provider = Provider {
    id: "grok",
    name: "Grok",
    line: "xAI's Voice Transcribe",
    base: "https://api.x.ai/v1",
    style: Style::Grok,
    key_page: "https://console.x.ai",
    key_shape: "xai-…",
    needs_key: true,
    models: &[("grok-voice-transcribe-2.0", "Grok Voice Transcribe 2.0")],
    english: &[],
    writes: true,
    writers: &[],
};

pub const CUSTOM: Provider = Provider {
    id: "server",
    name: "Your own server",
    line: "Any OpenAI-compatible address: speaches, whisper.cpp, LocalAI, vLLM",
    base: "",
    style: Style::Form,
    key_page: "",
    key_shape: "If it asks for one",
    needs_key: false,
    models: &[("whisper-1", "whisper-1"), ("Systran/faster-whisper-large-v3", "faster-whisper large-v3")],
    english: &[],
    writes: true,
    writers: &[],
};

/// Every one, in the order Settings lists them.
pub const ALL: [Provider; 7] = [OPENROUTER, OPENAI, GROQ, MISTRAL, ELEVENLABS, GROK, CUSTOM];

pub fn of(id: &str) -> Option<&'static Provider> {
    ALL.iter().find(|provider| provider.id == id)
}

/// The API root of a pasted address: `http://box:8000/v1/audio/transcriptions`
/// is `http://box:8000/v1`, as the owner's desktop app cuts it back
/// (`providers.rs` `normalize_base_url`). None for what is no address.
pub fn root(address: &str) -> Option<String> {
    let mut url = address.trim().trim_end_matches('/').to_owned();
    for end in ["/audio/transcriptions", "/audio/translations", "/chat/completions", "/completions", "/responses", "/models"] {
        if url.to_ascii_lowercase().ends_with(end) {
            url.truncate(url.len() - end.len());
            break;
        }
    }
    let url = url.trim_end_matches('/').to_owned();
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split('/').next().unwrap_or_default();
    let fine = !host.is_empty() && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\\');
    fine.then_some(url)
}

/// Whether an id names a model that hears, as the owner's iPhone keyboard
/// tells them in a server's list
/// (`OT:…/Catalog/ModelCatalogService.swift`).
pub fn hears(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    if id.contains("realtime") || id.contains("tts") || id.contains("-live") {
        return false;
    }
    ["whisper", "transcri", "asr", "stt", "parakeet", "canary", "voxtral", "scribe", "sensevoice", "moonshine", "nova-", "chirp", "distil-large"]
        .iter()
        .any(|word| id.contains(word))
}

/// Whether an id names a model that writes, for tidying words.
pub fn writes(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    !hears(&id) && !["embed", "tts", "dall-e", "image", "moderation", "realtime", "audio", "rerank", "guard"].iter().any(|word| id.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_address_is_cut_back_to_its_root_and_nothing_else_passes() {
        assert_eq!(root("http://box:8000/v1/audio/transcriptions").as_deref(), Some("http://box:8000/v1"));
        assert_eq!(root(" https://api.groq.com/openai/v1/ ").as_deref(), Some("https://api.groq.com/openai/v1"));
        assert_eq!(root("ftp://box/v1"), None);
        assert_eq!(root("http://"), None);
        assert_eq!(root("http://box:8000/v1\"\nheader = x"), None);
    }
}
