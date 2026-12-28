//! Keys known by their form, for one that is pasted among a person's words:
//! each service gives its own a beginning and a length. Only a whole word of
//! a form listed here counts, alone on its line or as `NAME=value`. A wrong
//! guess would take words out of a message, so any other is left as it is.
//!
//! The forms, the names that builds publish and what looks random are T3
//! Code's (`packages/client-runtime/src/secretRequest.ts`), under the MIT
//! License: see LICENSE-T3CODE.

use super::NAME_MAX;
use std::ops::Range;

/// The letters a part of a key is made of.
#[derive(Clone, Copy)]
enum Of {
    Hex,
    Digits,
    Letters,
    /// Letters and digits.
    Word,
    /// Letters, digits, `_` and `-`.
    Wide,
}
use Of::*;

impl Of {
    fn has(self, c: u8) -> bool {
        match self {
            Hex => c.is_ascii_digit() || (b'a'..=b'f').contains(&c),
            Digits => c.is_ascii_digit(),
            Letters => c.is_ascii_alphabetic(),
            Word => c.is_ascii_alphanumeric(),
            Wide => c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'),
        }
    }
}

/// What follows a key's beginning, in its order: so many letters, or these.
enum Part {
    Many(Of, usize, usize),
    Is(&'static str),
}
use Part::{Is, Many};

/// Whether what follows is looked at too: a name in camel case and a slug
/// can have a beginning and a length of these.
#[derive(Clone, Copy, PartialEq)]
enum Looks {
    Random,
    /// Of letters alone, so that no digit is asked for.
    RandomLetters,
    Any,
}

struct Form {
    name: &'static str,
    begins: &'static [&'static str],
    then: &'static [Part],
    looks: Looks,
}

const fn form(name: &'static str, begins: &'static [&'static str], then: &'static [Part], looks: Looks) -> Form {
    Form { name, begins, then, looks }
}

const OPENAI: &[&str] = &["sk-proj-", "sk-svcacct-", "sk-admin-"];

const FORMS: &[Form] = &[
    form("OPENROUTER_API_KEY", &["sk-or-v1-"], &[Many(Hex, 64, 64)], Looks::Any),
    form("ANTHROPIC_API_KEY", &["sk-ant-api03-", "sk-ant-admin01-"], &[Many(Wide, 93, 93), Is("AA")], Looks::Random),
    form("CLAUDE_CODE_OAUTH_TOKEN", &["sk-ant-oat01-"], &[Many(Wide, 80, 120)], Looks::Random),
    form("OPENAI_API_KEY", OPENAI, &[Many(Wide, 74, 74), Is("T3BlbkFJ"), Many(Wide, 74, 74)], Looks::Random),
    form("OPENAI_API_KEY", OPENAI, &[Many(Wide, 74, 74), Is("T3BlbkFJ"), Many(Wide, 58, 58)], Looks::Random),
    form("OPENAI_API_KEY", OPENAI, &[Many(Wide, 58, 58), Is("T3BlbkFJ"), Many(Wide, 74, 74)], Looks::Random),
    form("OPENAI_API_KEY", OPENAI, &[Many(Wide, 58, 58), Is("T3BlbkFJ"), Many(Wide, 58, 58)], Looks::Random),
    form("OPENAI_API_KEY", &["sk-"], &[Many(Word, 20, 20), Is("T3BlbkFJ"), Many(Word, 20, 20)], Looks::Random),
    form("GITHUB_TOKEN", &["ghp_", "gho_", "ghu_", "ghs_", "ghr_"], &[Many(Word, 36, 36)], Looks::Random),
    form("GITHUB_TOKEN", &["github_pat_"], &[Many(Word, 22, 22), Is("_"), Many(Word, 59, 59)], Looks::Random),
    form("GOOGLE_API_KEY", &["AIza"], &[Many(Wide, 35, 35)], Looks::Random),
    form("GROQ_API_KEY", &["gsk_"], &[Many(Word, 52, 52)], Looks::Random),
    form("XAI_API_KEY", &["xai-"], &[Many(Word, 80, 80)], Looks::Random),
    form("HF_TOKEN", &["hf_"], &[Many(Letters, 34, 34)], Looks::RandomLetters),
    form("PERPLEXITY_API_KEY", &["pplx-"], &[Many(Word, 48, 48)], Looks::Random),
    form("REPLICATE_API_TOKEN", &["r8_"], &[Many(Word, 37, 37)], Looks::Random),
    form("STRIPE_SECRET_KEY", &["sk_live_", "sk_test_", "rk_live_", "rk_test_"], &[Many(Word, 24, 247)], Looks::Random),
    form("NPM_TOKEN", &["npm_"], &[Many(Word, 36, 36)], Looks::Random),
    form("LINEAR_API_KEY", &["lin_api_"], &[Many(Word, 40, 40)], Looks::Random),
    form("SENDGRID_API_KEY", &["SG."], &[Many(Wide, 22, 22), Is("."), Many(Wide, 43, 43)], Looks::Random),
    form("SLACK_TOKEN", &["xoxb-", "xoxp-"], &[Many(Digits, 6, MOST), Is("-"), Many(Digits, 6, MOST), Is("-"), Many(Word, 24, 64)], Looks::Any),
    form("SLACK_TOKEN", &["xoxb-", "xoxp-"], &[Many(Digits, 6, MOST), Is("-"), Many(Digits, 6, MOST), Is("-"), Many(Digits, 6, MOST), Is("-"), Many(Word, 24, 64)], Looks::Any),
];

/// What builds put into the pages they make: the value of such a name is one
/// its owner publishes anyway.
const PUBLISHED: &[&str] = &["NEXT_PUBLIC_", "NUXT_PUBLIC_", "EXPO_PUBLIC_", "PUBLIC_", "VITE_", "REACT_APP_", "VUE_APP_", "GATSBY_", "STORYBOOK_"];

/// The most a line with a key says.
const MOST: usize = 512;

/// A key that was found.
#[derive(Clone, PartialEq, Eq)]
pub struct Found {
    /// By its own `NAME=`, or by its form.
    pub name: String,
    pub value: String,
    /// The line it was, to be given back whole.
    pub line: String,
}

/// It says which key it is, and never the key.
impl std::fmt::Debug for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Found({}, {} letters)", self.name, self.value.chars().count())
    }
}

fn blank(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

/// A random text has small letters, two capitals side by side and a digit
/// somewhere; a name in camel case and a slug of words almost never do.
fn random(text: &str, digits: bool) -> bool {
    let bytes = text.as_bytes();
    bytes.iter().any(u8::is_ascii_lowercase) && bytes.windows(2).any(|two| two.iter().all(u8::is_ascii_uppercase)) && (!digits || bytes.iter().any(u8::is_ascii_digit))
}

impl Form {
    /// What follows the beginning, where `value` has this form.
    fn body<'a>(&self, value: &'a str) -> Option<&'a str> {
        let begins = self.begins.iter().find_map(|begins| value.strip_prefix(begins))?;
        let mut left = begins;
        for part in self.then {
            left = match part {
                Is(these) => left.strip_prefix(these)?,
                Many(of, least, most) => {
                    let n = left.bytes().take(*most).take_while(|c| of.has(*c)).count();
                    left.get(n..).filter(|_| n >= *least)?
                }
            };
        }
        // The same end of every key of a service says nothing of this one.
        let end = if let Some(Is(end)) = self.then.last() { end.len() } else { 0 };
        left.is_empty().then(|| &begins[..begins.len() - end])
    }
}

fn form_of(value: &str) -> Option<&'static str> {
    let (form, body) = FORMS.iter().find_map(|form| Some((form, form.body(value)?)))?;
    let looks = form.looks == Looks::Any || random(body, form.looks == Looks::Random);
    looks.then_some(form.name)
}

/// `NAME=value` as a shell reads it, with `export`, quotes and what is said
/// behind a `#`.
fn assigned(line: &str) -> Option<(&str, &str)> {
    let of = |line: &str| -> Option<(Range<usize>, Range<usize>)> {
        let name = line.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
        if name == 0 || name > NAME_MAX || line.as_bytes()[0].is_ascii_digit() {
            return None;
        }
        let rest = line[name..].trim_start_matches(blank).strip_prefix('=')?.trim_start_matches(blank);
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
        let rest = &rest[quote.map_or(0, char::len_utf8)..];
        let n = rest.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '#')).unwrap_or(rest.len());
        let (value, after) = rest.split_at(n);
        let after = match quote {
            Some(quote) => after.strip_prefix(quote)?,
            None => after,
        };
        let after = after.trim_start_matches(blank);
        if value.is_empty() || !after.is_empty() && !after.starts_with('#') {
            return None;
        }
        let from = line.len() - rest.len();
        Some((0..name, from..from + value.len()))
    };
    let exported = line.strip_prefix("export").filter(|rest| rest.starts_with(blank)).map(|rest| rest.trim_start_matches(blank));
    exported.into_iter().chain([line]).find_map(|line| of(line).map(|(name, value)| (&line[name], &line[value])))
}

/// The key `line` is, where that is all it says.
pub fn key(line: &str) -> Option<Found> {
    let said = line.trim();
    if said.is_empty() || said.encode_utf16().count() > MOST {
        return None;
    }
    let assigned = assigned(said);
    if assigned.is_some_and(|(name, _)| PUBLISHED.iter().any(|begins| name.to_ascii_uppercase().starts_with(begins))) {
        return None;
    }
    let value = assigned.map_or(said, |(_, value)| value);
    let name = form_of(value)?;
    Some(Found { name: assigned.map_or(name, |(name, _)| name).to_owned(), value: value.to_owned(), line: line.to_owned() })
}

#[cfg(test)]
#[path = "forms_cases.rs"]
mod tests;
