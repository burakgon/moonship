//! What a person can do about a server that did not answer, where that is one
//! plain thing. Its computer says only what is wrong, in sentences that the
//! phones know word for word; the page says this after them.

/// What to do about `why`, as its computer says it. `on` is that computer as
/// “ on orbit”, where it is another one.
pub fn way_out(why: &str, on: &str) -> Option<String> {
    let of = |before: &str, after: &str| why.strip_prefix(before)?.strip_suffix(after);
    if let Some(name) = of("The variable ", " is not set.") {
        let name = name.to_ascii_uppercase();
        let what = ["TOKEN", "KEY"].into_iter().find(|what| name.contains(what)).map_or_else(|| "value".to_owned(), str::to_lowercase);
        return Some(format!("Set it in your shell's startup file{on}, or write the {what} itself below."));
    }
    if let Some((program, _)) = why.split_once(" is not on this ") {
        // What a person installs has another name.
        let brings = [("npx", "Node.js"), ("npm", "Node.js"), ("uvx", "uv"), ("bunx", "Bun")].into_iter().find(|(known, _)| *known == program);
        return Some(match brings {
            Some((_, brings)) => format!("It comes with {brings}: install that{on}, then try again."),
            // The program an address is asked with is none of its command.
            None if program.starts_with("curl,") => format!("Install it{on}, then try again."),
            None => format!("Install it{on}, or correct the command below."),
        });
    }
    if why == "The server refused the token." {
        return Some("Write a new one below.".into());
    }
    if of("The address leads elsewhere, to ", ".").is_some() {
        return Some("If that is the server's own, write it below.".into());
    }
    if let Some(host) = of("No connection to ", ".") {
        let name = host.rsplit_once(':').filter(|(_, port)| port.bytes().all(|c| c.is_ascii_digit())).map_or(host, |(name, _)| name);
        let is_there = name == "[::1]" || name.starts_with("127.") || name == "localhost" || name.ends_with(".localhost");
        return is_there.then(|| format!("Start that server{on} first, then try again."));
    }
    let answers = of("The address answers ", ".").and_then(|status| status.parse::<u16>().ok());
    match answers {
        Some(404 | 405 | 410) => {}
        Some(500..=599) => return Some("The server has trouble itself: try again later.".into()),
        _ if why == "The address answers, but not as an MCP server." => {}
        _ => return None,
    }
    Some("The server's page names the one for MCP, often ending in /mcp.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sentences are those a try ends with (`mcp_list::client`, and
    /// `mcp_list::run` for what a server is started with).
    #[test]
    fn a_failure_with_one_plain_way_out_says_it() {
        const PAGE: &str = "The server's page names the one for MCP, often ending in /mcp.";
        for (why, here, there) in [
            ("The variable FIGMA_OAUTH_TOKEN is not set.", "Set it in your shell's startup file, or write the token itself below.", "Set it in your shell's startup file on orbit, or write the token itself below."),
            ("The variable context7_api_key is not set.", "Set it in your shell's startup file, or write the key itself below.", "Set it in your shell's startup file on orbit, or write the key itself below."),
            ("The variable DATABASE_URL is not set.", "Set it in your shell's startup file, or write the value itself below.", "Set it in your shell's startup file on orbit, or write the value itself below."),
            ("npx is not on this Mac.", "It comes with Node.js: install that, then try again.", "It comes with Node.js: install that on orbit, then try again."),
            ("uvx is not on this computer.", "It comes with uv: install that, then try again.", "It comes with uv: install that on orbit, then try again."),
            ("notes-server is not on this Mac.", "Install it, or correct the command below.", "Install it on orbit, or correct the command below."),
            ("curl, which asks an address, is not on this computer.", "Install it, then try again.", "Install it on orbit, then try again."),
            ("The server refused the token.", "Write a new one below.", "Write a new one below."),
            ("The address leads elsewhere, to mcp.example.com/v2.", "If that is the server's own, write it below.", "If that is the server's own, write it below."),
            ("The address answers, but not as an MCP server.", PAGE, PAGE),
            ("The address answers 404.", PAGE, PAGE),
            ("The address answers 503.", "The server has trouble itself: try again later.", "The server has trouble itself: try again later."),
            ("No connection to localhost:3845.", "Start that server first, then try again.", "Start that server on orbit first, then try again."),
            ("No connection to [::1]:3000.", "Start that server first, then try again.", "Start that server on orbit first, then try again."),
        ] {
            assert_eq!((way_out(why, "").as_deref(), way_out(why, " on orbit").as_deref()), (Some(here), Some(there)), "{why}");
        }
    }

    #[test]
    fn a_failure_that_has_several_ways_out_or_says_its_own_is_left() {
        for why in [
            "",
            "No answer within a minute.",
            "It ended at once.",
            "It ended without an answer.",
            "It could not be started.",
            "It answered with an error.",
            "The address answers 400.",
            "No connection to mcp.example.com.",
            "No connection to localhost.example.com:80.",
            "It speaks a newer MCP than this Moonship: update Moonship.",
            "This address is for SSE, an older way that most agents no longer take. The server's page may name a newer one, often ending in /mcp.",
        ] {
            assert_eq!(way_out(why, ""), None, "{why}");
        }
    }
}
