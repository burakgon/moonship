//! Two files of one name in an answer are told apart in its words (0.53):
//! behind a name that says no folder stands, quieter, as much of the way to
//! it as it takes. Nothing of it was written by the agent: it is not copied,
//! and no find looks through it.

use super::markdown::{ADDED, ASIDE, Block, CODE, Span};
use super::paths::each_span;
use super::pills::with_lines;
use super::view::linked;
use std::collections::{HashMap, HashSet};

/// The last `parts` of the folders of a path.
fn folders(path: &str, parts: usize) -> &str {
    let Some((way, _)) = path.rsplit_once('/') else { return "" };
    let from = way.rmatch_indices('/').nth(parts.max(1) - 1).map_or(0, |(at, _)| at + 1);
    &way[from..]
}

/// The file a span leads to, where it is called by nothing but its name.
fn named(span: &Span) -> Option<(String, String)> {
    let (path, _) = linked(span.link.as_deref()?)?;
    let name = path.rsplit('/').next().filter(|name| !name.is_empty())?.to_owned();
    (with_lines(span.text.trim()).0 == name).then_some((name, path))
}

/// Says behind each such name which one it is.
pub(super) fn told(blocks: &mut [Block]) {
    let mut paths: HashMap<String, HashSet<String>> = HashMap::new();
    let seen = std::cell::RefCell::new(&mut paths);
    // One that is written with its folder is another of that name too.
    each_span(blocks, &|span| {
        if let Some((path, _)) = span.link.as_deref().and_then(linked)
            && let Some(name) = path.rsplit('/').next()
        {
            seen.borrow_mut().entry(name.to_owned()).or_default().insert(path.clone());
        }
        vec![span]
    });
    paths.retain(|_, all| all.len() > 1);
    if paths.is_empty() {
        return;
    }
    each_span(blocks, &|span| {
        let Some((all, path)) = named(&span).and_then(|(name, path)| Some((paths.get(&name)?, path))) else { return vec![span] };
        let most = path.matches('/').count().max(1);
        let alone = |parts: &usize| all.iter().all(|other| *other == path || folders(other, *parts) != folders(&path, *parts));
        let folder = folders(&path, (1..most).find(alone).unwrap_or(most)).to_owned();
        if folder.is_empty() {
            return vec![span];
        }
        let end = span.end;
        let beside = Span { text: format!(" in {folder}"), style: span.style & !CODE | ASIDE | ADDED, link: span.link.clone(), src: end, end, drawn: None };
        vec![span, beside]
    });
}

#[cfg(test)]
mod tests {
    use super::super::markdown::parse;
    use super::*;

    fn read(text: &str) -> String {
        let mut blocks = parse(text, false);
        told(&mut blocks);
        let words = std::cell::RefCell::new(String::new());
        each_span(&mut blocks, &|span| {
            words.borrow_mut().push_str(&span.text);
            vec![span]
        });
        words.into_inner()
    }

    #[test]
    fn two_files_of_one_name_say_their_folders_and_others_do_not() {
        assert_eq!(read("See [mod.rs](/w/orbit/feed/mod.rs#L3), [mod.rs:9](/w/orbit/view/mod.rs#L9) and [main.rs](/w/orbit/main.rs)"), "See mod.rs in feed, mod.rs:9 in view and main.rs");
        // As much of the way as it takes.
        assert_eq!(read("[mod.rs](/w/a/feed/mod.rs) [mod.rs](/w/b/feed/mod.rs)"), "mod.rs in a/feed mod.rs in b/feed");
        // The same file twice is one, and what says its folder needs no more.
        assert_eq!(read("[mod.rs](/w/a/mod.rs) [mod.rs](/w/a/mod.rs#L4)"), "mod.rs mod.rs");
        assert_eq!(read("[a/mod.rs](/w/a/mod.rs) [mod.rs](/w/b/mod.rs)"), "a/mod.rs mod.rs in b");
        assert_eq!(read("[docs](https://example.com/mod.rs) [the parser](/w/a/mod.rs) [x](/w/b/mod.rs)"), "docs the parser x");
    }
}
