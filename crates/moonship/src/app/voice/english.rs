//! Said in one language and written in English: who does it, of what hears
//! the words and what tidies them, or why nobody can. A Whisper model gives
//! English as it hears, on this computer or on another; a service does where
//! it has such a model; and the model that tidies the words is asked for them
//! in English. Moonship asks nobody the person did not choose for that.

use super::{APPLE, Choices, Known};
use crate::hearing::providers;

/// Who puts what is said into English.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// Who hears it, so that it comes in English.
    Hearer,
    /// The model that tidies it, once it was heard.
    Tidier,
}

/// Who does it as `voice` is set, with the services `ready` that have what
/// they need. Or why nobody can, and what a person can choose.
pub fn by(voice: &Choices, ready: &[&str]) -> Result<By, String> {
    let tidier = voice.tidy.split_once(' ').is_some_and(|(id, _)| ready.contains(&id));
    let or = |by: Option<By>, why: String| by.or(tidier.then_some(By::Tidier)).ok_or(why);
    let hears = |id: &str, model: Option<String>| hearer(id, model, tidier);
    match voice.hears.as_str() {
        "" => Err("Choose who hears your words first.".into()),
        APPLE => or(None, "Apple Speech writes the language it hears. Choose Whisper, or a model under Tidy the text.".into()),
        id => {
            let (id, model) = match id.strip_prefix("computer ") {
                // What it hears with: a service of its own or a model on it.
                Some(name) => match voice.model(&format!("@{name}")).as_deref().and_then(|what| what.split_once(' ')) {
                    Some((service, model)) => (service.to_owned(), Some(model.to_owned())),
                    None => return Err(format!("Choose what {name} hears with first.")),
                },
                None => (id.to_owned(), voice.model(id)),
            };
            hears(&id, model).or_else(|why| or(None, why))
        }
    }
}

/// Whether the service or the Whisper models `id` hear in English with
/// `model`, or why not. One whose own server may not, though it is asked as
/// one that does, leaves it to the `tidier` where there is one.
fn hearer(id: &str, model: Option<String>, tidier: bool) -> Result<By, String> {
    if id == "model" {
        let Some(model) = model.and_then(|id| crate::hear::model(&id)) else { return Err("Choose a Whisper model first.".into()) };
        return if model.translate { Ok(By::Hearer) } else { Err(format!("{} writes the language it hears. Choose another Whisper model, such as Large v3 or Small, or one under Tidy the text.", model.name)) };
    }
    let Some(service) = providers::of(id) else { return Err("Choose who hears your words first.".into()) };
    let model = model.unwrap_or_else(|| service.models.first().map(|(id, _)| (*id).to_owned()).unwrap_or_default());
    match service.english {
        [] if service.base.is_empty() && !tidier => Ok(By::Hearer),
        [] => Err(format!("{} writes the language it hears. Choose a model under Tidy the text.", service.name)),
        models if models.contains(&model.as_str()) => Ok(By::Hearer),
        models => {
            let with = models.iter().filter_map(|id| service.models.iter().find(|(of, _)| of == id)).map(|(_, name)| *name).next().unwrap_or(models[0]);
            Err(format!("{} writes English with {with} alone. Choose that model of it, or one under Tidy the text.", service.name))
        }
    }
}

/// What the switch says: who does it as `voice` is set, or why it is shut.
/// While the keychain is still asked it is shut for no missing key.
pub fn line(known: &Known, voice: &Choices) -> Result<String, String> {
    let ready = if known.keyed.is_none() { providers::ALL.iter().map(|p| p.id).collect() } else { known.ready.clone() };
    Ok(match by(voice, &ready)? {
        By::Hearer => format!("Say it in any language: {} writes it in English.", super::heard_by::name(voice)),
        By::Tidier => {
            let who = voice.tidy.split_once(' ').and_then(|(id, _)| providers::of(id)).map_or("the model", |p| p.name);
            format!("Say it in any language: {who} puts it into English as it tidies it, once you stop.")
        }
    })
}

/// Why another computer, `name`, could not hear: one with an older Moonship
/// knows no English.
pub fn elsewhere(name: &str, why: String) -> String {
    if why.contains("no voice command english") { format!("Moonship on {name} is too old to write it in English. Update it there.") } else { why }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(hears: &str, models: &str, tidy: &str) -> Choices {
        Choices { hears: hears.into(), models: models.into(), tidy: tidy.into(), ..Choices::default() }
    }

    #[test]
    fn it_is_put_into_english_by_who_hears_where_that_can_else_by_what_tidies_and_else_said_why_not() {
        let ready = ["openai", "groq", "server"];
        let done = |hears: &str, models: &str, tidy: &str| by(&voice(hears, models, tidy), &ready);
        for (hears, models, who) in [
            ("model", "model=small", By::Hearer),
            ("model", "model=large-v3", By::Hearer),
            ("openai", "openai=whisper-1", By::Hearer),
            ("groq", "groq=whisper-large-v3", By::Hearer),
            // A server of one's own that takes speech as OpenAI's does.
            ("server", "", By::Hearer),
            ("computer workbench", "@workbench=model medium", By::Hearer),
            ("computer workbench", "@workbench=openai whisper-1", By::Hearer),
        ] {
            assert_eq!(done(hears, models, "fillers"), Ok(who), "{hears} {models}");
        }
        for (hears, models, why) in [
            ("", "", "Choose who hears"),
            (APPLE, "", "Apple Speech writes the language it hears."),
            ("model", "", "Choose a Whisper model first."),
            ("model", "model=large-v3-turbo", "Large v3 Turbo writes the language it hears."),
            ("model", "model=small.en", "Small, English writes the language it hears."),
            ("openai", "", "OpenAI writes English with Whisper alone."),
            ("groq", "groq=whisper-large-v3-turbo", "Groq writes English with Whisper Large v3 alone."),
            ("elevenlabs", "", "ElevenLabs writes the language it hears."),
            ("computer workbench", "", "Choose what workbench hears with first."),
            ("computer workbench", "@workbench=model large-v3-turbo", "Large v3 Turbo writes the language it hears."),
        ] {
            let told = done(hears, models, "fillers").unwrap_err();
            assert!(told.starts_with(why), "{told}");
            // The model that tidies does it, where somebody hears at all.
            if !told.contains(" first.") {
                assert_eq!(done(hears, models, "openai gpt-6-luna"), Ok(By::Tidier), "{hears} {models}");
                assert!(done(hears, models, "mistral mistral-small-latest").is_err(), "it has no key");
            }
        }
        assert_eq!(done("server", "", "openai gpt-6-luna"), Ok(By::Tidier), "a server of one's own may have no such model");
    }

    #[test]
    fn the_switch_is_not_shut_while_the_keychain_is_asked_and_an_older_computer_is_named() {
        let voice = voice(APPLE, "", "openai gpt-6-luna");
        let mut known = Known::default();
        assert_eq!(line(&known, &voice).unwrap(), "Say it in any language: OpenAI puts it into English as it tidies it, once you stop.");
        known.keyed = Some(Ok(crate::hearing::Keyed::default()));
        assert!(line(&known, &voice).unwrap_err().starts_with("Apple Speech writes the language it hears."));
        assert_eq!(elsewhere("workbench", "no voice command english".into()), "Moonship on workbench is too old to write it in English. Update it there.");
        assert_eq!(elsewhere("workbench", "the key was refused".into()), "the key was refused");
    }
}
