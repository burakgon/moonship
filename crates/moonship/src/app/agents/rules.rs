//! What the model and effort selects of an account offer, by the rules of
//! the options of a start (`new_tab::NewTab::choices` and `set`): a copy of
//! them as free functions, to be one with those where the branches meet.
use crate::agents::Agent;
use crate::models::{Model, effort_label};

/// The models an account can start with: Default first, holding where it
/// names none, then each its agent lists; one it names that the list has
/// not, or while the list is not known, after Default as it is named.
/// Each is its label, whether it holds, and its value.
pub fn models(listed: Option<&[Model]>, model: &str) -> Vec<(String, bool, String)> {
    let mut choices = vec![("Default".to_owned(), model.is_empty(), String::new())];
    let listed = listed.unwrap_or_default();
    if !model.is_empty() && !listed.iter().any(|m| m.id == model) {
        choices.push((model.to_owned(), true, model.to_owned()));
    }
    choices.extend(listed.iter().map(|m| (m.label.clone(), m.id == model, m.id.clone())));
    choices
}

/// The efforts of the model it starts with: Default first, except for
/// Antigravity, which names a level of each model as a model of its own and
/// always says one. Of a model its list has not, Default and the one it
/// names.
pub fn efforts(agent: Agent, listed: Option<&[Model]>, model: &str, effort: &str) -> Vec<(String, bool, String)> {
    let found = listed.unwrap_or_default().iter().find(|m| m.id == model);
    let levels: Vec<String> = match found {
        Some(m) => m.efforts.clone(),
        None if effort.is_empty() => Vec::new(),
        None => vec![effort.to_owned()],
    };
    let none = (agent != Agent::Antigravity || levels.is_empty()).then(|| ("Default".to_owned(), effort.is_empty(), String::new()));
    none.into_iter().chain(levels.iter().map(|level| (effort_label(level), level == effort, level.clone()))).collect()
}

/// The effort an account keeps when its model becomes `model`: its own
/// where the model has it; for Antigravity the model's default level or its
/// first; else none.
pub fn effort_after(agent: Agent, listed: Option<&[Model]>, model: &str, effort: &str) -> String {
    match listed.unwrap_or_default().iter().find(|m| m.id == model) {
        None => String::new(),
        Some(m) if m.efforts.iter().any(|level| level == effort) => effort.to_owned(),
        Some(m) if agent == Agent::Antigravity => [&m.default].into_iter().chain(m.efforts.first()).find(|level| !level.is_empty()).cloned().unwrap_or_default(),
        Some(_) => String::new(),
    }
}

/// What a model's select says: its label, the id where the list has it
/// not, Default for none.
pub fn model_label(listed: Option<&[Model]>, model: &str) -> String {
    if model.is_empty() {
        return "Default".to_owned();
    }
    listed.unwrap_or_default().iter().find(|m| m.id == model).map_or_else(|| model.to_owned(), |m| m.label.clone())
}

/// What an effort's select says.
pub fn effort_words(effort: &str) -> String {
    effort_label(effort)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, efforts: &[&str], default: &str) -> Model {
        Model { id: id.into(), label: id.to_uppercase(), efforts: efforts.iter().map(|e| (*e).to_owned()).collect(), default: default.into() }
    }

    #[test]
    fn the_selects_offer_what_the_options_of_a_start_offer_and_keep_an_effort_by_their_rules() {
        let listed = [model("opus", &["low", "high", "xhigh"], ""), model("haiku", &[], "")];
        let labels = |choices: Vec<(String, bool, String)>| choices.into_iter().map(|(label, holds, _)| format!("{}{label}", if holds { "*" } else { "" })).collect::<Vec<_>>();
        assert_eq!(labels(models(Some(&listed), "")), ["*Default", "OPUS", "HAIKU"]);
        assert_eq!(labels(models(Some(&listed), "opus")), ["Default", "*OPUS", "HAIKU"]);
        // One it names that is not listed, or while nothing is.
        assert_eq!(labels(models(Some(&listed), "sonnet-9")), ["Default", "*sonnet-9", "OPUS", "HAIKU"]);
        assert_eq!(labels(models(None, "")), ["*Default"]);
        assert_eq!(labels(efforts(Agent::Claude, Some(&listed), "opus", "high")), ["Default", "Low", "*High", "XHigh"]);
        assert_eq!(labels(efforts(Agent::Claude, Some(&listed), "", "")), ["*Default"]);
        assert_eq!(labels(efforts(Agent::Claude, None, "opus", "high")), ["Default", "*High"]);
        // Antigravity always says a level.
        let agy = [model("flash", &["low", "high"], "high")];
        assert_eq!(labels(efforts(Agent::Antigravity, Some(&agy), "flash", "low")), ["*Low", "High"]);
        assert_eq!(effort_after(Agent::Antigravity, Some(&agy), "flash", ""), "high");
        assert_eq!(effort_after(Agent::Antigravity, Some(&[model("flash", &["low"], "")]), "flash", ""), "low");
        // Kept where the new model has it, else none.
        assert_eq!(effort_after(Agent::Claude, Some(&listed), "opus", "high"), "high");
        assert_eq!(effort_after(Agent::Claude, Some(&listed), "haiku", "high"), "");
        assert_eq!(effort_after(Agent::Claude, Some(&listed), "", "high"), "");
        assert_eq!((model_label(Some(&listed), "opus"), model_label(None, ""), model_label(None, "x")), ("OPUS".into(), "Default".into(), "x".into()));
    }
}
