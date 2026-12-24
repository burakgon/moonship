//! Signing an agent in to a server, from the page.

/// Answers `signin NAME AGENT PROFILE`, `signed NAME AGENT PROFILE` and
/// `finish NAME AGENT PROFILE ADDRESS`.
pub fn asked(words: &[&str]) -> Result<String, String> {
    match words {
        ["signin" | "signed", _, _, _] | ["finish", _, _, _, _] => Err("Moonship cannot sign an agent in yet.".into()),
        _ => Err(super::asked::UNKNOWN.into()),
    }
}
