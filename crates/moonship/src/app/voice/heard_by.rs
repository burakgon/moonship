//! Who hears the person's words, as one row of Settings says it and its
//! menu offers it: who was chosen, what they want before they can hear, and
//! why they cannot. Each one's models, keys and address are rows of their
//! own, under Advanced.
use super::{APPLE, Choices, HEARS, Known, LocalModel};
use crate::app::{settings_screen::capitalized, text_field::visible};
use crate::hear::bytes;
use crate::hearing::providers::{self, Provider};

/// Said while nobody is chosen: under the row, and where one would talk.
pub const CHOOSE: &str = "Choose who hears your words.";
pub const NO_APPLE: &str = "Apple Speech is not on this computer. Choose who hears your words.";
const HERE: &str = if cfg!(target_os = "macos") { "On This Mac" } else { "On This Computer" };

/// What one who may hear wants first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wants {
    /// A model to hear with: on this computer, or on another by its name.
    Model(Option<String>),
    /// The model chosen on this computer, which is not all there: what a
    /// press does about its download.
    Download(&'static str),
    /// A key, for the service at this place in `HEARS`.
    Key(u8),
    /// The address of the person's own server.
    Address,
}

impl Wants {
    /// What its button says.
    pub fn words(&self) -> &'static str {
        match self {
            Wants::Model(_) => "Choose a Model",
            Wants::Download(does) => does,
            Wants::Key(_) => "Add Key",
            Wants::Address => "Add Address",
        }
    }
}

/// One who may hear, as the menu offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    pub name: String,
    /// What the settings call it.
    pub id: String,
    pub holds: bool,
    /// What it wants first, or how it stands, at the end of its row.
    pub says: String,
    /// What is asked for before it is chosen.
    pub wants: Option<Wants>,
}

/// Said of a computer that hears and is not connected.
pub fn offline(name: &str) -> String {
    format!("{} is not connected. Connect it, or choose who hears your words.", visible(name))
}

/// Said where a model cannot hear, this Moonship having no program for it.
pub fn no_program() -> String {
    format!("This Moonship has no program to hear with a model on {}. Hear with a service or another computer.", if cfg!(target_os = "macos") { "this Mac" } else { "this computer" })
}

/// Why it is not known whether a key is kept.
pub fn unasked(why: &str) -> String {
    format!("{}.", capitalized(why.trim_end_matches('.')))
}

/// How far a model is that is not all there, and what its button does.
pub fn download(m: &LocalModel) -> Option<(String, &'static str)> {
    Some(match m.state.as_str() {
        "ready" => return None,
        "downloading" => (format!("Downloading: {} of {}.", bytes(m.have), bytes(m.size)), "Stop"),
        "stopped" => (format!("Stopped at {} of {}.", bytes(m.have), bytes(m.size)), "Go On"),
        "failed" => (format!("The download failed: {}.", m.error.trim_end_matches('.')), "Go On"),
        _ => (format!("Not downloaded yet: {}.", bytes(m.size)), "Download"),
    })
}

/// The same in a word or two, for a menu; none of one that is not here at
/// all.
pub fn standing(m: &LocalModel) -> Option<String> {
    Some(match m.state.as_str() {
        "ready" => "downloaded".into(),
        "downloading" => format!("downloading, {}%", m.have.saturating_mul(100).checked_div(m.size).unwrap_or(0)),
        "stopped" => "stopped".into(),
        "failed" => "failed".into(),
        _ => return None,
    })
}

/// Who was chosen, as the row shows it.
pub fn name(voice: &Choices) -> String {
    match voice.hears.as_str() {
        "" => "Choose…".into(),
        APPLE => "Apple Speech".into(),
        "model" => "Whisper".into(),
        id => match id.strip_prefix("computer ") {
            Some(name) => visible(name),
            None => providers::of(id).map_or_else(|| visible(id), |p| p.name.into()),
        },
    }
}

/// What the row says under its name and asks for at its end while who was
/// chosen cannot hear, or failed when last asked: nothing of one who hears.
pub fn state(known: &Known, voice: &Choices) -> (Option<String>, Option<Wants>) {
    let hears = voice.hears.as_str();
    let failed = || known.failed(hears);
    if let Some(name) = hears.strip_prefix("computer ") {
        if !known.computers.iter().any(|computer| computer == name) {
            return (Some(offline(name)), None);
        }
        return (None, voice.model(&format!("@{name}")).is_none().then(|| Wants::Model(Some(name.to_owned()))));
    }
    match (hears, providers::of(hears)) {
        (APPLE, _) => ((!known.recognizes).then(|| NO_APPLE.into()), None),
        ("model", _) if !known.models.helper => (Some(no_program()), None),
        ("model", _) => match known.models.chosen(voice).map(download) {
            None => (failed(), Some(Wants::Model(None))),
            Some(None) => (None, None),
            // Why a download could not even start comes after how far it is.
            Some(Some((far, does))) => (Some([Some(far), failed()].into_iter().flatten().collect::<Vec<_>>().join(" ")), Some(Wants::Download(does))),
        },
        (_, Some(p)) if p.base.is_empty() => match &known.keyed {
            _ if providers::root(&voice.server).is_none() => (None, Some(Wants::Address)),
            Some(Ok(keyed)) if keyed.moved => (Some(moved(voice)), Some(Wants::Key(place(p)))),
            _ => (failed(), None),
        },
        (_, Some(p)) => match &known.keyed {
            None => (Some("Asking the keychain…".into()), None),
            Some(Err(why)) => (Some(unasked(why)), None),
            Some(Ok(_)) => (failed(), (!known.ready.contains(&p.id)).then(|| Wants::Key(place(p)))),
        },
        (_, None) => (Some(CHOOSE.into()), None),
    }
}

/// Said where the own server has another address than its key was given for:
/// the key does not go there.
pub fn moved(voice: &Choices) -> String {
    format!("The address changed since its key was given: the key is not sent to {}. Give it again for this address.", voice.server)
}

fn place(p: &Provider) -> u8 {
    HEARS.iter().position(|id| *id == p.id).unwrap_or(0) as u8
}

/// Who may hear, in the menu's groups: what hears on this computer, the
/// other computers, the services by the person's key, those that have one
/// first, and the person's own server.
pub fn menu(known: &Known, voice: &Choices) -> Vec<(&'static str, Vec<Who>)> {
    let who = |name: String, id: &str, says: &str, wants: Option<Wants>| {
        let says = match &wants {
            Some(Wants::Address) => "Address…".into(),
            Some(wants) => format!("{}…", wants.words()),
            None => says.to_owned(),
        };
        Who { name, id: id.to_owned(), holds: voice.hears == id, says, wants }
    };
    let mut here = Vec::new();
    if known.recognizes {
        here.push(who("Apple Speech".into(), APPLE, "", None));
    }
    if known.models.helper {
        let model = known.models.chosen(voice);
        // Chosen and not there yet: its row says how far it is.
        let says = model.filter(|m| m.state != "ready").map(|m| standing(m).map_or_else(|| "Not downloaded".into(), |said| capitalized(&said)));
        here.push(who("Whisper".into(), "model", &says.unwrap_or_default(), model.is_none().then_some(Wants::Model(None))));
    }
    let mut computers: Vec<Who> = known
        .computers
        .iter()
        .map(|name| who(visible(name), &format!("computer {name}"), "", voice.model(&format!("@{name}")).is_none().then(|| Wants::Model(Some(name.clone())))))
        .collect();
    if let Some(name) = voice.hears.strip_prefix("computer ").filter(|name| !known.computers.iter().any(|computer| computer == name)) {
        computers.push(who(visible(name), &voice.hears, "Not connected", None));
    }
    // Whether one has no key is known once the keychain told.
    let told = matches!(known.keyed, Some(Ok(_)));
    let (keyed, without): (Vec<&Provider>, Vec<&Provider>) = providers::ALL.iter().filter(|p| !p.base.is_empty()).partition(|p| known.ready.contains(&p.id) || !told);
    let services = keyed.into_iter().map(|p| who(p.name.into(), p.id, "", None)).chain(without.into_iter().map(|p| who(p.name.into(), p.id, "", Some(Wants::Key(place(p))))));
    let own = &providers::CUSTOM;
    let server = who(own.name.into(), own.id, "", providers::root(&voice.server).is_none().then_some(Wants::Address));
    [(HERE, here), ("Your Computers", computers), ("With Your Key", services.collect()), ("", vec![server])].into_iter().filter(|(_, all)| !all.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::voice::Models;
    use crate::hearing::Keyed;

    fn model(state: &str) -> LocalModel {
        LocalModel { id: "turbo".into(), name: "Turbo".into(), size: 1_500_000_000, have: 78_000_000, state: state.into(), ..LocalModel::default() }
    }

    /// A computer that can hear with models, connected to studio, with a key
    /// for Groq alone; with the Mac's own recognizer where `apple`.
    fn known(apple: bool) -> Known {
        Known {
            possible: true,
            recognizes: apple,
            ready: vec!["groq"],
            computers: vec!["studio".into()],
            keyed: Some(Ok(Keyed { ids: vec!["groq"], moved: false })),
            models: Models { helper: true, list: vec![model("absent")], ..Models::default() },
            ..Known::default()
        }
    }

    fn hears(who: &str) -> Choices {
        Choices { hears: who.into(), models: "@studio=openai whisper-1".into(), ..Choices::default() }
    }

    #[test]
    fn the_menu_offers_everyone_in_four_groups_and_says_what_each_wants_first() {
        let shown = |known: &Known, voice: &Choices| {
            menu(known, voice).into_iter().map(|(group, all)| (group, all.iter().map(|who| format!("{}{}{}{}", if who.holds { "✓ " } else { "" }, who.name, if who.says.is_empty() { "" } else { " | " }, who.says)).collect::<Vec<_>>())).collect::<Vec<_>>()
        };
        let services = vec!["Groq".to_owned(), "OpenRouter | Add Key…".into(), "OpenAI | Add Key…".into(), "Mistral | Add Key…".into(), "ElevenLabs | Add Key…".into(), "Grok | Add Key…".into()];
        let server = ("", vec!["Your own server | Address…".to_owned()]);
        assert_eq!(
            shown(&known(true), &hears(APPLE)),
            [(HERE, vec!["✓ Apple Speech".to_owned(), "Whisper | Choose a Model…".into()]), ("Your Computers", vec!["studio".into()]), ("With Your Key", services.clone()), server.clone()]
        );
        // A new Linux: nothing chosen, no recognizer of its own; and one
        // without the program for models has no group of its own at all.
        assert_eq!(shown(&known(false), &hears(""))[0], (HERE, vec!["Whisper | Choose a Model…".to_owned()]));
        let bare = Known { models: Models::default(), computers: vec![], ..known(false) };
        assert_eq!(shown(&bare, &hears("")), [("With Your Key", services), server]);
        // Every one of them can be chosen: with nothing in the way, or with
        // what it asks for first.
        for (group, all) in menu(&known(true), &hears("")) {
            for who in all {
                assert!(who.wants.is_some() || hears("").set("voice-hears", &who.id).is_ok(), "{group}: {who:?}");
                assert!(!who.holds);
            }
        }
        // A computer whose model is not chosen asks for it; the one chosen
        // stands there though it is not connected.
        let voice = Choices { models: String::new(), ..hears("computer mini") };
        assert_eq!(shown(&known(true), &voice)[1], ("Your Computers", vec!["studio | Choose a Model…".to_owned(), "✓ mini | Not connected".into()]));
        // A model chosen and not there yet is no reason to choose another.
        for (state, says) in [("absent", "Whisper | Not downloaded"), ("downloading", "Whisper | Downloading, 5%"), ("stopped", "Whisper | Stopped"), ("failed", "Whisper | Failed"), ("ready", "Whisper")] {
            let known = Known { models: Models { helper: true, list: vec![model(state)], ..Models::default() }, ..known(false) };
            assert_eq!(shown(&known, &Choices { models: "model=turbo".into(), ..hears("") })[0].1, [says]);
        }
        // Not known yet, or not told: no key is asked for in vain.
        for keyed in [None, Some(Err("the keychain answered -25293".to_owned()))] {
            let known = Known { keyed, ready: vec![], ..known(true) };
            assert_eq!(shown(&known, &hears(APPLE))[2].1, ["OpenRouter", "OpenAI", "Groq", "Mistral", "ElevenLabs", "Grok"]);
        }
    }

    #[test]
    fn the_row_says_who_hears_and_what_is_in_the_way() {
        let of = |known: &Known, voice: &Choices| {
            let (line, wants) = state(known, voice);
            (name(voice), line.unwrap_or_default(), wants.map_or("", |wants| wants.words()))
        };
        let row = |name: &str, line: &str, wants: &'static str| (name.to_owned(), line.to_owned(), wants);
        let mac = known(true);
        // One who hears says nothing more.
        assert_eq!(of(&mac, &hears(APPLE)), row("Apple Speech", "", ""));
        assert_eq!(of(&mac, &hears("computer studio")), row("studio", "", ""));
        assert_eq!(of(&mac, &hears("groq")), row("Groq", "", ""));
        assert_eq!(of(&mac, &Choices { server: "http://localhost:8000/v1".into(), ..hears("server") }), row("Your own server", "", ""));
        // Nobody chosen, or one this computer does not have.
        assert_eq!(of(&known(false), &hears("")), row("Choose…", "Choose who hears your words.", ""));
        assert_eq!(of(&known(false), &hears(APPLE)), row("Apple Speech", NO_APPLE, ""));
        assert_eq!(of(&Known { models: Models::default(), ..known(false) }, &hears("model")), row("Whisper", &no_program(), ""));
        // What is missing has its button.
        assert_eq!(of(&mac, &hears("model")), row("Whisper", "", "Choose a Model"));
        assert_eq!(of(&mac, &Choices { models: String::new(), ..hears("computer studio") }), row("studio", "", "Choose a Model"));
        assert_eq!(of(&mac, &hears("openai")), row("OpenAI", "", "Add Key"));
        assert_eq!(state(&mac, &hears("openai")).1, Some(Wants::Key(4)));
        assert_eq!(of(&mac, &hears("server")), row("Your own server", "", "Add Address"));
        assert_eq!(of(&mac, &hears("computer mini")), row("mini", "mini is not connected. Connect it, or choose who hears your words.", ""));
        // A model on its way says how much of it has come.
        for (state, line, does) in [
            ("absent", "Not downloaded yet: 1.50 GB.", "Download"),
            ("downloading", "Downloading: 78 MB of 1.50 GB.", "Stop"),
            ("stopped", "Stopped at 78 MB of 1.50 GB.", "Go On"),
            ("failed", "The download failed: no route to the host.", "Go On"),
            ("ready", "", ""),
        ] {
            let list = vec![LocalModel { error: "no route to the host.".into(), ..model(state) }];
            let known = Known { models: Models { helper: true, list, ..Models::default() }, ..known(true) };
            assert_eq!(of(&known, &Choices { models: "model=turbo".into(), ..hears("model") }), row("Whisper", line, does));
        }
        // What failed says why; what went well is said in its own row.
        let checked = |id: &str, said: Result<&str, &str>| Known { checks: vec![(id.into(), said.map(str::to_owned).map_err(str::to_owned))], ..known(true) };
        assert_eq!(of(&checked("groq", Ok("Connected: 3 models that hear.")), &hears("groq")), row("Groq", "", ""));
        assert_eq!(of(&checked("groq", Err("Groq: it does not know this key.")), &hears("groq")), row("Groq", "Groq: it does not know this key.", ""));
        assert_eq!(of(&checked("groq", Err("Groq: it does not know this key.")), &hears(APPLE)), row("Apple Speech", "", ""));
        let short = checked("model", Err("Turbo needs 1.51 GB and this computer has 900 MB free."));
        assert_eq!(of(&short, &Choices { models: "model=turbo".into(), ..hears("model") }), row("Whisper", "Not downloaded yet: 1.50 GB. Turbo needs 1.51 GB and this computer has 900 MB free.", "Download"));
        // The keychain asked, or not answering, in one sentence.
        assert_eq!(of(&Known { keyed: None, ..known(true) }, &hears("openai")), row("OpenAI", "Asking the keychain…", ""));
        for (why, line) in [("the keychain answered -25293", "The keychain answered -25293."), ("The keychain did not answer in time: it may be locked.", "The keychain did not answer in time: it may be locked.")] {
            assert_eq!(of(&Known { keyed: Some(Err(why.into())), ..known(true) }, &hears("openai")), row("OpenAI", line, ""));
        }
        // A key given for another address of the own server.
        let moved = Known { keyed: Some(Ok(Keyed { ids: vec![], moved: true })), ..known(true) };
        let (_, line, wants) = of(&moved, &Choices { server: "http://localhost:9000/v1".into(), ..hears("server") });
        assert!(line.contains("not sent to http://localhost:9000/v1") && wants == "Add Key", "{line}");
    }
}
