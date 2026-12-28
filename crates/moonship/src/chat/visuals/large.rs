//! The document around a page, wherever one is drawn: the page stands in it in
//! a frame that is no place of its own, with all it is made of in the words of
//! that frame. So nothing in it leads the page around it elsewhere, by itself
//! or by a press, and a frame it makes is a stranger to it.
//!
//! Opened large, by itself in a browser, it is what the file holds that the
//! browser is given, and a link in it opens beside it. Where it stands in its
//! answer ([`around`]) whoever draws it has the links.
use super::markup::{self, Part};

/// What the page around lets in, and so at most the one in it, whose own
/// policy is tighter: no file of this computer, whoever asks for one there.
const AROUND: &str = "default-src 'none'; script-src 'unsafe-inline' https: data: blob:; style-src 'unsafe-inline' https: data: blob:; font-src https: data: blob:; img-src https: data: blob:; form-action 'none'";

/// The frame's words are at no address: a link to a part of the page is one
/// from here on, not to a file that has no such part. Said before the page's
/// policy, which lets nobody say it again.
const HERE: &str = "<base href=\"about:srcdoc\">";

/// Room around it, which in an answer the answer has.
const ROOM: &str = "<style>body{padding:24px}</style>";

/// A link a script makes opens beside the page too.
const BESIDE: &str = r#"<script>addEventListener("click",event=>{const link=event.composedPath().find(of=>of.localName==="a"||of.localName==="area");const to=link?.getAttribute("href")??link?.getAttribute("xlink:href");if(to&&!/^\s*(#|javascript:)/i.test(to)){link.setAttribute("target","_blank");link.setAttribute("rel","noopener noreferrer")}},true)</script>"#;

/// The document that shows the page `html`, as its computer gave it, by the
/// name of `title` and in these `colours` (`colours::of`). Whether a script
/// `runs` in it its computer says.
pub fn document(title: &str, html: &str, runs: bool, colours: &str) -> String {
    const THEME: &str = "<style id=\"moonship-theme\">";
    const ENDS: &str = "</style>";
    let mut changes = beside(html);
    let head = html.find("<head>").map(|at| at + "<head>".len());
    changes.extend(head.map(|at| (at..at, HERE.to_owned())));
    if let Some(from) = html.find(THEME).map(|at| at + THEME.len())
        && let Some(to) = html[from..].find(ENDS).map(|at| from + at)
    {
        changes.push((from..to, colours.to_owned()));
        let after = to + ENDS.len();
        changes.push((after..after, format!("{ROOM}{}", if runs { BESIDE } else { "" })));
    }
    changes.sort_by_key(|(at, _)| at.start);
    let (title, more) = (escaped(title), changes.iter().map(|(_, with)| with.len()).sum::<usize>());
    let mut all = String::with_capacity(html.len() + html.len() / 16 + more + (2 << 10));
    begins(&format!("<title>{title}</title>\n<style>{colours}html,body{{background:var(--background)}}"), &format!("<body><iframe title=\"{title}\" sandbox=\"allow-scripts allow-forms allow-popups allow-popups-to-escape-sandbox\" srcdoc"), &mut all);
    let mut from = 0;
    for (at, with) in changes {
        all.push_str(&escaped(&html[from..at.start]));
        all.push_str(&escaped(&with));
        from = at.end;
    }
    all.push_str(&escaped(&html[from..]));
    all.push_str(ENDS_FRAME);
    all
}

/// The document that shows the page `html` in its answer, as large as the
/// view it is given to. The frame lets a script in for the one of whoever
/// draws it: one of the page's own runs where its policy says so.
///
/// Where no script `runs`, the view keeps every one out, and WebKit then
/// leaves out the words of a frame as it reads a document, as it does with a
/// script. There the page is in the words of the body, and the script beside
/// it makes the frame (`app/webs/beside.js`).
pub fn around(html: &str, runs: bool) -> String {
    let mut all = String::with_capacity(html.len() + html.len() / 16 + (2 << 10));
    begins("<style>:root{color-scheme:light dark}", if runs { "<body><iframe sandbox=\"allow-scripts\" srcdoc" } else { "<body data-page" }, &mut all);
    let head = html.find("<head>").map_or(0, |at| at + "<head>".len());
    all.push_str(&escaped(&html[..head]));
    all.push_str(&escaped(HERE));
    all.push_str(&escaped(&html[head..]));
    all.push_str(if runs { ENDS_FRAME } else { ENDS_BODY });
    all
}

/// Such a document up to the words of the page: `head` is what stands there
/// beside what is there always and begins its style, `body` what it has from
/// there to the name of what holds those words.
fn begins(head: &str, body: &str, all: &mut String) {
    all.push_str("<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
    all.push_str(&format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{AROUND}\">\n<meta name=\"referrer\" content=\"no-referrer\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n"));
    all.push_str(&format!("{head}html,body{{height:100%;margin:0;overflow:hidden}}iframe{{display:block;width:100%;height:100%;border:0}}</style>\n</head>\n{body}=\""));
}

const ENDS_FRAME: &str = "\"></iframe></body>\n</html>\n";
const ENDS_BODY: &str = "\"></body>\n</html>\n";

/// What makes each link of `page` open beside it, but those to a part of it.
fn beside(page: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let out = |part: Part| {
        let Part::Tag(tag) = part else { return None };
        if !matches!(tag.name.as_str(), "a" | "area") {
            return None;
        }
        let to = tag.attributes.iter().find(|of| matches!(of.name.as_str(), "href" | "xlink:href"))?;
        let to = markup::said(&page[to.value.clone()]);
        let to = to.trim_start_matches(|c: char| c.is_whitespace() || c.is_control());
        let within = to.starts_with('#') || to.get(..11).is_some_and(|scheme| scheme.eq_ignore_ascii_case("javascript:"));
        // Before any other: of two of a name the first one is heard.
        let at = tag.at.start + 1 + tag.name.len();
        (!within).then(|| (at..at, " target=\"_blank\" rel=\"noopener noreferrer\"".to_owned()))
    };
    markup::parts(page).filter_map(out).collect()
}

/// `text` as it stands in an attribute, or between two tags.
fn escaped(text: &str) -> String {
    let mut all = String::with_capacity(text.len() + text.len() / 16);
    for c in text.chars() {
        match c {
            '&' => all.push_str("&amp;"),
            '"' => all.push_str("&quot;"),
            '<' => all.push_str("&lt;"),
            c => all.push(c),
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme;
    use crate::chat::visuals::{colours, document, pictures::Pictures};
    use std::path::Path;

    /// The page as its computer gives it, and as it stands in the frame.
    fn opened(page: &str) -> (String, String, String) {
        let pictures = Pictures::of(page, Path::new("/nowhere/visuals/claude-orbit"), None);
        let html = document::whole(page, &pictures);
        let all = super::document("Latency <by> \"region\" & more", &html, document::runs(page, &pictures), &colours::of(&theme::DARK));
        let frame = markup::parts(&all).find_map(|part| match part {
            Part::Tag(tag) if tag.name == "iframe" => Some(tag),
            _ => None,
        });
        let frame = frame.expect("a frame");
        let value = |name: &str| frame.attributes.iter().find(|of| of.name == name).map(|of| markup::said(&all[of.value.clone()])).unwrap();
        assert_eq!(value("sandbox"), "allow-scripts allow-forms allow-popups allow-popups-to-escape-sandbox");
        assert_eq!(value("title"), "Latency <by> \"region\" & more");
        let within = value("srcdoc");
        (html, all, within)
    }

    #[test]
    fn a_page_opened_large_is_whole_in_a_frame_of_no_place() {
        let page = "<h1 class='a \"b\"'>5 < 6 &amp; 7 &lt; 8</h1><script>if (1 < 2 && \"x\") {}</script>";
        let (html, all, within) = opened(page);
        assert!(within.ends_with(page), "{within}");
        // Nothing of the page stands outside its frame.
        assert_eq!(all.matches("<script").count(), 0, "{all}");
        assert!(all.contains("<title>Latency &lt;by> &quot;region&quot; &amp; more</title>"), "{all}");
        // It is the one its computer gave but for its colours, now those of
        // the window alone, room around it, and where its links open.
        let dark = colours::of(&theme::DARK);
        assert!(within.contains(&format!("<style id=\"moonship-theme\">{dark}</style>{ROOM}<script>addEventListener(\"click\"")), "{within}");
        assert!(!within.contains("prefers-color-scheme") && !within.contains(&colours::of(&theme::LIGHT)));
        let policy = |of: &str| of.split_once("Content-Security-Policy\" content=\"").unwrap().1.split_once('"').unwrap().0.to_owned();
        assert_eq!(policy(&within), policy(&html));
        assert!(within.find("<base href=\"about:srcdoc\">").unwrap() < within.find("Content-Security-Policy").unwrap(), "{within}");
        // The page around holds no file of this computer and no other page.
        let around = policy(&all);
        assert!(around.starts_with("default-src 'none'; ") && !around.contains("file") && !around.contains('*') && !around.contains("frame-src") && !around.contains("connect-src"), "{around}");
    }

    #[test]
    fn a_page_stands_in_its_answer_in_a_frame_of_no_place_that_may_run_a_script_alone() {
        let html = document::whole(r##"<a href="#there">"there" & back</a><script>1 < 2</script>"##, &Pictures::of("", Path::new("/nowhere/visuals/claude-orbit"), None));
        let value = |all: &str, tag: &str, name: &str| {
            let tag = markup::parts(all).find_map(|part| if let Part::Tag(of) = part { (of.name == tag).then_some(of) } else { None }).expect(tag);
            tag.attributes.iter().find(|of| of.name == name).map(|of| markup::said(&all[of.value.clone()]).to_string()).expect(name)
        };
        let all = around(&html, true);
        assert_eq!(value(&all, "iframe", "sandbox"), "allow-scripts");
        // It is the page as its computer gave it, whose links to a part of it
        // are links from here on.
        let page = html.replacen("<head>", &format!("<head>{HERE}"), 1);
        assert_eq!(value(&all, "iframe", "srcdoc"), page);
        assert_eq!((all.matches("<iframe").count(), all.matches("<script").count()), (1, 0), "{all}");
        assert!(all.find(AROUND).unwrap() < all.find("<iframe").unwrap());
        // Where no script runs the frame is made of the same words later.
        let all = around(&html, false);
        assert_eq!(value(&all, "body", "data-page"), page);
        assert_eq!((all.matches("<iframe").count(), all.matches("<script").count()), (0, 0), "{all}");
        assert!(all.find(AROUND).unwrap() < all.find("<body").unwrap());
    }

    #[test]
    fn a_page_no_script_runs_in_has_none_of_ours_opened_large_either() {
        for before in ["", r#"<script>1</script><img src="/orbit/gone.png">"#] {
            let (_, _, within) = opened(&format!(r#"{before}<a href="https://orbit.example/a">a</a>"#));
            assert!(!within.contains("addEventListener"), "{within}");
            assert!(within.ends_with(r#"<a target="_blank" rel="noopener noreferrer" href="https://orbit.example/a">a</a>"#), "{within}");
        }
    }

    #[test]
    fn a_link_in_a_page_opened_large_opens_beside_it() {
        const NEW: &str = " target=\"_blank\" rel=\"noopener noreferrer\"";
        for (link, is) in [
            (r#"<a href="https://orbit.example">"#, format!(r#"<a{NEW} href="https://orbit.example">"#)),
            (r#"<A class=x HREF=//orbit.example/b target="_self">"#, format!(r#"<A{NEW} class=x HREF=//orbit.example/b target="_self">"#)),
            (r#"<area href="mailto:a@orbit.example">"#, format!(r#"<area{NEW} href="mailto:a@orbit.example">"#)),
            (r#"<svg><a xlink:href="https://orbit.example/c">"#, format!(r#"<svg><a{NEW} xlink:href="https://orbit.example/c">"#)),
        ] {
            let (_, _, within) = opened(link);
            assert!(within.ends_with(&is), "{within}");
        }
        for stays in ["<a href=\"#part\">", "<a href=' #part'>", "<a href=\"&#35;part\">", "<a name=x>", "<a href=\"JavaScript:sort(1)\">", "<abbr href=x>", "<script>'<a href=\"https://orbit.example\">'</script>"] {
            let (_, _, within) = opened(stays);
            assert!(within.ends_with(stays), "{within}");
        }
    }
}
