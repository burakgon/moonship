//! Why an agent asks for something, in its own words: on the card while that
//! waits, and once it was answered under the line which that leaves, where a
//! command alone says nothing of what it was for.

use super::js::J;

/// How a program says in its first line that a sub-agent asks.
pub(crate) const WHOSE: &str = "For a sub-agent";

/// Whose a card is by the first line of its reason, and the reason without
/// that.
pub(crate) fn whose(why: &str) -> Option<(String, &str)> {
    let (first, rest) = why.split_once('\n').unwrap_or((why, ""));
    let named = first.strip_prefix("The sub-agent “").and_then(|named| named.strip_suffix("” asks.")).map(|name| format!("{WHOSE}: {name}"));
    let told = (first == WHOSE || first.strip_prefix(WHOSE).is_some_and(|name| name.starts_with(": "))).then(|| first.to_owned());
    named.or(told).map(|whose| (whose, rest))
}

/// Why the card `ask` asks to be allowed something, without whose it is:
/// nothing of one whose words are not its agent's, as of a sign-in, or of the
/// question whether a folder is trusted.
pub(crate) fn of(ask: &J) -> &str {
    let ours = ask.flag("trust") || ask.get("signs").is_some();
    let why = ask.str("why").filter(|_| !ours && ask.str("of") == Some("allow")).unwrap_or_default();
    whose(why).map_or(why, |(_, rest)| rest).trim()
}

/// The same of one that was answered.
pub(crate) fn stays(ask: &J) -> &str {
    if ask.str("state") == Some("answered") { of(ask) } else { "" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_says_whose_it_is_in_its_first_line_and_not_once_more() {
        let of = |why: &str| whose(why).map(|(whose, rest)| (whose, rest.to_owned()));
        let said = |whose: &str, rest: &str| Some((whose.to_owned(), rest.to_owned()));
        assert_eq!(of("For a sub-agent: Bench runner\nIt works in /tmp/orbit-2\nTo measure it"), said("For a sub-agent: Bench runner", "It works in /tmp/orbit-2\nTo measure it"));
        assert_eq!(of("The sub-agent “Check the tests” asks.\nNeeds access to /etc/x."), said("For a sub-agent: Check the tests", "Needs access to /etc/x."));
        assert_eq!([of("For a sub-agent"), of("For a sub-agent: Planner")], [said("For a sub-agent", ""), said("For a sub-agent: Planner", "")]);
        assert_eq!([of("To measure it"), of(""), of("For a sub-agents’ list\nAnd more"), of("To measure it\nFor a sub-agent: Not first")], [None, None, None, None]);
    }

    #[test]
    fn the_reason_stays_once_a_card_was_answered_where_it_is_the_agents() {
        let card = |more: &str| J::parse(&format!(r#"{{"id":"a","kind":"ask","of":"allow","state":"answered","why":"For a sub-agent: Planner\nTo measure it\n"{more}}}"#)).unwrap();
        assert_eq!(stays(&card("")), "To measure it");
        for ours in [r#","trust":true"#, r#","signs":"codex""#] {
            assert_eq!(stays(&card(ours)), "", "{ours}");
        }
        assert_eq!([stays(&card("").with("state", "open")), stays(&card("").with("state", "gone")), of(&card("").with("state", "open"))], ["", "", "To measure it"]);
        assert_eq!([of(&card("").with("of", "choose")), of(&J::obj().with("of", "allow"))], ["", ""]);
    }
}
