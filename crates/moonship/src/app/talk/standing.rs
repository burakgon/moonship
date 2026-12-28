//! An approval's answers in few words, as their buttons have them. An agent
//! names an answer that allows more than this once in a sentence, with its
//! rule and the folder it is for written out ("Yes, and don't ask again for
//! npm test commands in /Users/ada/Developer/orbit"): the button says what
//! for ("Always for npm test"), and its tip all that the agent says. Words it
//! does not know stay whole, but for the way to a folder. Where an answer
//! holds for this conversation alone, its button says so.

use super::access;
use super::text;

/// The most letters of what it allows on a button: where all the answers of a
/// card stand beside each other so, and where they do not; and the most of
/// the first of several rules, which then stands for them.
pub(super) const LONG: usize = 56;
pub(super) const SHORT: usize = 34;
const FIRST: usize = 26;

/// What an answer that allows more is called on its button, what it allows in
/// `most` letters.
pub(super) fn short(name: &str, most: usize) -> String {
    let whole = text::as_is(name).replace('’', "'");
    let said = bare(&whole);
    let low = said.to_ascii_lowercase();
    let after = |head: &str| low.starts_with(head).then(|| said[head.len()..].trim_start_matches(':').trim());
    let yes = ["yes, and ", "yes, "].into_iter().find(|head| low.starts_with(head)).map_or(0, str::len);
    let (said_on, low_on) = (&said[yes..], &low[yes..]);
    let on = |head: &str| low_on.starts_with(head).then(|| said_on[head.len()..].trim_start_matches(':').trim());
    let rule = |rest: &str| rule(rest, most);
    if let Some(rest) = on("don't ask again for") {
        return format!("Always for {}", rule(&placeless(rest)));
    }
    if let Some(rest) = on("always allow access to ") {
        return format!("Always for {}", last(rest.rsplit_once(" from this ").map_or(rest, |(place, _)| place)));
    }
    if let Some(rest) = on("allow reading from ") {
        let (place, here) = scope(rest.rsplit_once(" from this ").map_or(rest, |(place, _)| place));
        return format!("Allow Reading {}{here}", last(place));
    }
    if let Some(rest) = on("allow all edits") {
        let (place, here) = scope(rest);
        let place = place.trim().strip_prefix("in ").map(|place| format!(" in {}", last(place))).unwrap_or_default();
        return format!("Allow All Edits{place}{here}");
    }
    // The agent goes on in another of its modes, by the name that has here.
    let mode = ["switch to ", "use ", "auto-"].into_iter().find_map(on).map(|mode| mode.trim_end_matches(" mode").trim());
    if let Some(mode) = mode.filter(|_| yes > 0) {
        let mode = if low_on.starts_with("auto-accept") { "accept edits" } else { mode };
        let named = access::named(mode);
        if named != mode {
            return format!("Allow and Switch to {named}");
        }
    }
    let begins = "commands that ";
    if let Some(rest) = on("always allow in this conversation for ").map(|rest| rest.strip_prefix(begins).map_or(rest, begun)) {
        return format!("Allow {} in This Chat", rule(rest));
    }
    if let Some(rest) = on("always allow for ").map(|rest| rest.strip_prefix(begins).map_or(rest, begun)) {
        return format!("Always for {}", rule(rest));
    }
    // What a chat of Moonship's own names.
    if low == "always allow commands that begin like this" {
        return "Always for Commands Like This".to_owned();
    }
    if let Some(rest) = after("always allow ") {
        return match in_this_chat(rest) {
            Some("this command") => "Allow This Command in This Chat".to_owned(),
            Some("this") => "Allow This in This Chat".to_owned(),
            Some(rest) => format!("Allow {} in This Chat", rule(&placeless(rest))),
            None => format!("Always for {}", rule(rest.strip_prefix(begins).map_or(rest, begun))),
        };
    }
    if let Some(rest) = after("allow ").and_then(in_this_chat) {
        return match rest.strip_prefix("changes in ") {
            Some(place) => format!("Allow Changes in {} in This Chat", last(place)),
            None => format!("Allow {} in This Chat", rule(rest)),
        };
    }
    match low.as_str() {
        "allow in this chat" | "yes, for the rest of this chat" => "Allow in This Chat".to_owned(),
        "always allow" => "Always Allow".to_owned(),
        _ => placed(name),
    }
}

/// What a yes to a plan is called: the agent names with it how it goes on,
/// in one of its modes.
pub(super) fn of_plan(name: &str) -> String {
    let low = text::as_is(name).to_lowercase();
    let modes = [("use auto mode", "Yes, in Auto"), ("auto-accept edits", "Yes, Accept Edits"), ("manually approve edits", "Yes, Ask Before Edits"), ("bypass permissions", "Yes, with Full Access")];
    let of = |(words, short): &(&str, &'static str)| low.strip_suffix(words).filter(|yes| matches!(*yes, "yes, " | "yes, and ")).map(|_| (*short).to_owned());
    modes.iter().find_map(of).unwrap_or_else(|| placed(name))
}

/// The same once it was given, as the conversation keeps it: what was allowed.
pub(super) fn given(name: &str) -> String {
    let short = short(name, LONG);
    let named = |rest: &str| {
        let heads = [("All Edits", "all edits"), ("Changes in ", "changes in "), ("Reading ", "reading "), ("This Command", "this command"), ("This", "this")];
        heads.into_iter().find_map(|(head, said)| rest.strip_prefix(head).map(|rest| format!("{said}{rest}"))).unwrap_or_else(|| rest.to_owned())
    };
    let chat = |rest: &str| rest.strip_suffix(" in This Chat").map_or_else(|| named(rest), |rest| format!("{} in this chat", named(rest)));
    if let Some(rest) = short.strip_prefix("Always for ") {
        format!("Allowed, always for {rest}")
    } else if let Some(mode) = short.strip_prefix("Allow and Switch to ") {
        format!("Allowed, on in {mode}")
    } else if let Some(rest) = short.strip_prefix("Allow in This Chat").filter(|rest| rest.is_empty()) {
        format!("Allowed in this chat{rest}")
    } else if let Some(rest) = short.strip_prefix("Allow ") {
        format!("Allowed {}", chat(rest))
    } else {
        short
    }
}

/// What holds for this conversation alone, by how its words end.
fn in_this_chat(rest: &str) -> Option<&str> {
    let end = " in this chat";
    let at = rest.len().checked_sub(end.len()).filter(|at| rest.is_char_boundary(*at))?;
    rest[at..].eq_ignore_ascii_case(end).then(|| &rest[..at])
}

/// The words without what stands after them: how it does it, or its key.
fn bare(name: &str) -> &str {
    let mut said = name.split(" · ").next().unwrap_or(name).trim_end();
    while let Some((before, _)) = said.strip_suffix(')').and_then(|rest| rest.rsplit_once(" (")) {
        said = before.trim_end();
    }
    // "… for this session (shift+tab)" had its key in brackets, and what the
    // mode does before that.
    match said.find(" (auto-") {
        Some(at) => said[..at].trim_end(),
        None => said,
    }
}

/// A rule without the folder it is for and the word for what it allows:
/// "npm test commands in /Users/ada/orbit" is "npm test".
fn placeless(rest: &str) -> String {
    let rest = rest.rsplit_once(" in ").filter(|(rule, place)| place.starts_with(['/', '~']) && !rule.ends_with("changes")).map_or(rest, |(rule, _)| rule);
    rest.strip_suffix(" commands").filter(|rule| *rule != "similar").unwrap_or(rest).to_owned()
}

/// What commands begin with: "start with 'sleep'" is "sleep".
fn begun(rest: &str) -> &str {
    let rest = ["start with ", "begin with "].into_iter().find_map(|head| rest.strip_prefix(head)).unwrap_or(rest);
    rest.trim_matches(['\'', '"', '`'])
}

/// A place and, where the answer holds for this conversation alone, that.
fn scope(rest: &str) -> (&str, &'static str) {
    match [" during this session", "during this session", " for this session"].into_iter().find_map(|end| rest.strip_suffix(end)) {
        Some(place) => (place, " in This Chat"),
        None => (rest, ""),
    }
}

/// The name of a folder or a file, without the way to it.
fn last(place: &str) -> &str {
    let whole = place.trim();
    let place = whole.trim_end_matches("/**").trim_end_matches('/');
    // All of the disk, whose name is that alone.
    if place.is_empty() && whole.starts_with('/') {
        return "/";
    }
    place.rsplit('/').next().filter(|last| !last.is_empty()).unwrap_or(place)
}

/// A rule in `most` letters: whole, else the first of several, or as far as
/// it goes.
fn rule(rule: &str, most: usize) -> String {
    let rule = placed(rule.trim().trim_end_matches(":*").trim_end_matches(" *").trim());
    if rule.chars().count() <= most {
        return rule;
    }
    let first = rule.split(", ").next().and_then(|first| first.split(" and ").next()).unwrap_or(&rule);
    if first.len() < rule.len() && first.chars().count() <= FIRST {
        return format!("{first} and more");
    }
    let cut: String = rule.chars().take(most - 2).collect();
    let at = cut.rfind(' ').filter(|at| *at > cut.len() / 2).unwrap_or(cut.len());
    format!("{}…", cut[..at].trim_end())
}

/// Words with each way to a file or a folder as its name alone.
fn placed(words: &str) -> String {
    let short = |word: &str| {
        let way = word.starts_with(['/', '~']) && word.matches('/').count() > 1;
        if way { last(word).to_owned() } else { word.to_owned() }
    };
    words.split(' ').map(short).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_allows_more_says_what_for_and_no_way_to_a_folder() {
        for (said, on) in [
            ("Yes, and don't ask again for rm -rf dist and ./build.sh --production commands in /private/tmp/labs/3/home/hava-durumu", "Always for rm -rf dist and more"),
            ("Yes, and don’t ask again for npm test commands in ~/Developer/orbit", "Always for npm test"),
            ("Yes, and don’t ask again for: printenv LAB_VISUALS *", "Always for printenv LAB_VISUALS"),
            ("Yes, and don't ask again for example.com", "Always for example.com"),
            ("Yes, and don't ask again for lab - paint commands in /w/orbit", "Always for lab - paint"),
            ("Yes, and don't ask again for similar commands in /w/orbit", "Always for similar commands"),
            ("Yes, and don't ask again for cat /Users/ada/Developer/orbit/notes.txt", "Always for cat notes.txt"),
            ("Yes, and don't ask again for cargo test --workspace --no-fail-fast --release", "Always for cargo test --workspace…"),
            ("Yes, and always allow access to /private/tmp/quite/far/down/Developer/orbit from this project", "Always for orbit"),
            ("Yes, and switch to auto mode · auto mode handles these prompts for you", "Allow and Switch to Auto"),
            ("Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)", "Allow and Switch to Accept Edits"),
            ("Yes, and auto-accept edits", "Allow and Switch to Accept Edits"),
            ("Yes, allow all edits during this session (shift+tab)", "Allow All Edits in This Chat"),
            ("Yes, allow all edits in src/app/ during this session (shift+tab)", "Allow All Edits in app in This Chat"),
            ("Yes, allow reading from /private/tmp/labs/rig during this session", "Allow Reading rig in This Chat"),
            ("Yes, allow reading from Downloads/ from this project", "Allow Reading Downloads"),
            // The whole disk is the furthest of all, and says so.
            ("Yes, and always allow access to / from this project", "Always for /"),
            ("Yes, allow reading from /** during this session", "Allow Reading / in This Chat"),
            ("Yes, allow all edits in / during this session", "Allow All Edits in / in This Chat"),
            ("Allow changes in / in this chat", "Allow Changes in / in This Chat"),
            ("Yes, and always allow in this conversation for commands that start with 'sleep'", "Allow sleep in This Chat"),
            ("Yes, and always allow for commands that start with 'sleep' (Persist to settings.json)", "Always for sleep"),
            ("Always allow npm test in this chat", "Allow npm test in This Chat"),
            ("Always allow cargo bench and changes in /w/build in this chat", "Allow cargo bench and changes in build in This Chat"),
            ("Always allow this command in this chat", "Allow This Command in This Chat"),
            ("Always allow commands that begin with npm run", "Always for npm run"),
            ("Always allow e.com", "Always for e.com"),
            ("Always allow commands that begin like this", "Always for Commands Like This"),
            ("Allow changes in ~/Developer/notes in this chat", "Allow Changes in notes in This Chat"),
            ("Allow Edits for This Chat", "Allow Edits for This Chat"),
            ("Allow in this chat", "Allow in This Chat"),
            ("Always allow", "Always Allow"),
            ("Yes, for the rest of this chat", "Allow in This Chat"),
        ] {
            assert_eq!(short(said, SHORT), on, "{said}");
        }
        // Where there is room all of what it allows is named.
        let several = "Yes, and don't ask again for rm -rf dist and ./build.sh --production commands in /w/hava-durumu";
        assert_eq!(short(several, LONG), "Always for rm -rf dist and ./build.sh --production");
    }

    #[test]
    fn a_yes_to_a_plan_says_how_the_agent_goes_on() {
        for (said, on) in [
            ("Yes, and use auto mode", "Yes, in Auto"),
            ("Yes, auto-accept edits", "Yes, Accept Edits"),
            ("Yes, and auto-accept edits", "Yes, Accept Edits"),
            ("Yes, manually approve edits", "Yes, Ask Before Edits"),
            ("Yes, and bypass permissions", "Yes, with Full Access"),
            ("Yes, Go Ahead", "Yes, Go Ahead"),
            ("Keep Planning with 2 Notes", "Keep Planning with 2 Notes"),
            ("Yes, clear context (23% used) and auto-accept edits", "Yes, clear context (23% used) and auto-accept edits"),
        ] {
            assert_eq!(of_plan(said), on, "{said}");
        }
    }

    #[test]
    fn what_was_allowed_is_said_as_done() {
        for (said, on) in [
            ("Yes, and don't ask again for npm test commands in /w/orbit", "Allowed, always for npm test"),
            ("Always Allow npm test in This Chat", "Allowed npm test in this chat"),
            ("Yes, allow all edits during this session (shift+tab)", "Allowed all edits in this chat"),
            ("Allow changes in ~/Developer/notes in this chat", "Allowed changes in notes in this chat"),
            ("Yes, allow reading from / during this session", "Allowed reading / in this chat"),
            ("Always allow this command in this chat", "Allowed this command in this chat"),
            ("Yes, and switch to auto mode · auto mode handles these prompts for you", "Allowed, on in Auto"),
            ("Allow in this chat", "Allowed in this chat"),
            ("Yes, Go Ahead", "Yes, Go Ahead"),
        ] {
            assert_eq!(given(said), on, "{said}");
        }
    }

    /// What is not known stays in the agent's words, and what a name hides
    /// is named here as in all that is asked.
    #[test]
    fn what_is_not_known_stays_as_the_agent_says_it() {
        assert_eq!(short("Yes, and let it use the camera until noon", SHORT), "Yes, and let it use the camera until noon");
        assert_eq!(short("Yes, and trust /Users/ada/Developer/orbit too", SHORT), "Yes, and trust orbit too");
        assert_eq!(short("Yes, and don't ask again for rm\u{202e} -rf commands in /w", SHORT), "Always for rm‹U+202E› -rf");
    }
}
