//! A page as whoever draws it gets it: whole, ready for a view of the web,
//! with what holds it in before anything of its own. Nobody adds to it.
//!
//! What a page may do is said by its policy, and by none of its own beside
//! it: scripts, styles, fonts and pictures of its own or from the six
//! places that keep them for everybody, and nothing else. It can ask for
//! nothing and hold no other page. One with a picture of this computer in it
//! is sealed: no script runs, and it reaches no place at all.
//!
//! No policy has a word for a name that is looked up, and a browser looks one
//! up, or goes to a place beforehand, for whoever asks. So no tag of a page
//! asks for that, and one without a script reaches the six places alone. A
//! script can make such a tag itself: whether one runs is told with the page
//! ([`runs`]), and who draws it has the last word (`docs/chat.md`).
use super::{colours, markup::{self, Part}, pictures::{self, Pictures}};
use crate::app::theme;
use std::ops::Range;

const PLACES: &str = "https://cdn.jsdelivr.net https://unpkg.com https://cdnjs.cloudflare.com https://esm.sh https://fonts.googleapis.com https://fonts.gstatic.com";

fn policy(sealed: bool, runs: bool) -> String {
    let from = if sealed { "data: blob:".to_owned() } else { format!("data: blob: {PLACES}") };
    let scripts = if runs { format!("'unsafe-inline' {from}") } else { "'none'".to_owned() };
    format!(
        "default-src 'none'; script-src {scripts}; style-src 'unsafe-inline' {from}; font-src {from}; img-src {from}; connect-src 'none'; frame-src 'none'; child-src 'none'; worker-src 'none'; object-src 'none'; media-src 'none'; manifest-src 'none'; form-action 'none'; base-uri 'none'"
    )
}

/// Whether `host` is one of the six places a page may take something from.
pub fn is_place(host: &str) -> bool {
    PLACES.split(' ').filter_map(|place| place.strip_prefix("https://")).any(|place| place.eq_ignore_ascii_case(host))
}

/// The page's own words stand on the ground of the conversation, as its
/// answers do.
const BASE: &str = "html{background:var(--background);color:var(--foreground);font:14px/1.5 var(--font-sans);-webkit-text-size-adjust:100%}body{margin:0}code,pre,kbd,samp{font-family:var(--font-mono)}";

/// What a page keeps lasts as long as it is open: it has no store of its own,
/// and asking for one would end its script. And no policy has a word for what
/// browsers have for calls, which reach any place: they are gone from the
/// page's own window. A frame the page makes has them again, so whoever draws
/// it says the first line in every frame, before what is in it.
const FIRST: &str = r#"for(const name of["RTCPeerConnection","webkitRTCPeerConnection"])try{Object.defineProperty(window,name,{value:undefined})}catch{}
for(const name of["localStorage","sessionStorage"])try{const kept=new Map,does={getItem:key=>kept.get(`${key}`)??null,setItem:(key,value)=>void kept.set(`${key}`,`${value}`),removeItem:key=>void kept.delete(`${key}`),clear:()=>kept.clear(),key:at=>[...kept.keys()][at]??null};Object.defineProperty(window,name,{configurable:true,value:new Proxy(does,{get:(_,key)=>key==="length"?kept.size:Object.hasOwn(does,key)?does[key]:kept.get(key),set:(_,key,value)=>(kept.set(key,`${value}`),true),has:(_,key)=>key==="length"||Object.hasOwn(does,key)||kept.has(key),deleteProperty:(_,key)=>(kept.delete(key),true),ownKeys:()=>[...kept.keys()],getOwnPropertyDescriptor:(_,key)=>kept.has(key)?{value:kept.get(key),writable:true,enumerable:true,configurable:true}:undefined})})}catch{}"#;

/// The first line of that: what whoever draws a page says in every frame of
/// it, before what is in it.
pub fn first() -> &'static str {
    FIRST.split_once('\n').map_or(FIRST, |(first, _)| first)
}

/// Whether a script of `page` runs where it is drawn: it has one, and no
/// picture of this computer. Where this says no, its policy lets none run,
/// so that nothing depends on every script being known for one.
pub fn runs(page: &str, pictures: &Pictures) -> bool {
    let orders = |of: &markup::Attribute| of.name.starts_with("on") || markup::said(&page[of.value.clone()]).trim_start().get(..11).is_some_and(|said| said.eq_ignore_ascii_case("javascript:"));
    let has = |part: Part| matches!(part, Part::Tag(tag) if tag.name == "script" || tag.attributes.iter().any(orders));
    !pictures.any() && (!markup::anywhere(page, &["script"]).0.is_empty() || markup::parts(page).any(has))
}

/// The whole document of `page`, with its `pictures` in it.
pub fn whole(page: &str, pictures: &Pictures) -> String {
    made(page, pictures, pictures.any(), runs(page, pictures))
}

/// The whole document of a page somebody wrote as code, to be looked at: no
/// script of it runs, and it reaches no place and no file.
pub fn sealed(page: &str) -> String {
    made(page, &Pictures::default(), true, false)
}

fn made(page: &str, pictures: &Pictures, sealed: bool, runs: bool) -> String {
    let mut changes = pictures.filled();
    changes.extend(leads_out(page));
    changes.sort_by_key(|(at, _)| at.start);
    let more: usize = changes.iter().map(|(_, with)| with.len()).sum();
    let mut all = String::with_capacity(page.len() + more + (8 << 10));
    let (light, dark) = (colours::of(&theme::LIGHT), colours::of(&theme::DARK));
    all.push_str("<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
    all.push_str(&format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{}\">\n", policy(sealed, runs)));
    all.push_str("<meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">\n<meta name=\"referrer\" content=\"no-referrer\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    all.push_str(&format!("<style id=\"moonship-theme\">{light}@media (prefers-color-scheme:dark){{{dark}}}</style>\n<style>{BASE}</style>\n"));
    if runs {
        all.push_str(&format!("<script>{FIRST}</script>\n"));
    }
    // The head stays open: a page written whole goes on in it, and one that
    // is only a part of one begins its body by itself.
    let mut from = 0;
    for (at, with) in changes {
        if at.start < from {
            continue;
        }
        all.push_str(&page[from..at.start]);
        all.push_str(&with);
        from = at.end;
    }
    all.push_str(&page[from..]);
    all
}

/// What of `page` will not be there as it is drawn, for whoever wrote it and
/// does not see it: its policy keeps that out, and no browser says so.
pub fn kept_out(page: &str, sealed: bool) -> Vec<String> {
    let (mut scripts, mut from_the_web, mut others) = (false, false, Vec::new());
    for part in markup::parts(page) {
        let Part::Tag(tag) = part else { continue };
        let value = |name: &str| tag.attributes.iter().find(|of| of.name == name).map(|of| markup::said(&page[of.value.clone()]).trim().to_owned());
        scripts |= tag.name == "script";
        let address = match tag.name.as_str() {
            "link" => value("rel").filter(|rel| rel.split_ascii_whitespace().any(|rel| rel.eq_ignore_ascii_case("stylesheet"))).and_then(|_| value("href")),
            "script" | "img" => value("src").filter(|src| tag.name != "img" || !pictures::is_local(src)),
            _ => None,
        };
        let Some(address) = address.filter(|address| !address.is_empty() && !address.starts_with('#')) else { continue };
        let is = |begins: &str| address.get(..begins.len()).is_some_and(|said| said.eq_ignore_ascii_case(begins));
        if is("data:") || is("blob:") {
            continue;
        }
        if PLACES.split(' ').any(|place| is(place) && address[place.len()..].starts_with('/')) {
            from_the_web = true;
        } else if !others.contains(&address) {
            others.push(address);
        }
    }
    let places = PLACES.replace("https://", "").replace(' ', ", ");
    let mut said: Vec<String> = others.iter().map(|address| format!("{} is not loaded: write it into the page, or take it from one of {places}.", address.chars().take(200).collect::<String>())).collect();
    if sealed && (scripts || from_the_web) {
        said.push("A picture of this computer is in the page, so no script runs in it and nothing is loaded from the web.".into());
    }
    said
}

/// What a `<link>` may be to the page. What these load its policy has a word
/// for; for any other a browser may go to a place by itself, or knock there.
const LINKS: [&str; 4] = ["stylesheet", "alternate", "preload", "modulepreload"];

/// What a `<meta>` may order, for the same reason. A policy is not among
/// them: WebKit reports what one keeps out of a frame to any place it names.
const ORDERS: [&str; 4] = ["content-type", "content-language", "default-style", "x-ua-compatible"];

/// What stands there for any other: no browser knows it. And for the page in
/// a frame: a blank, written so that it is one without quotes too.
const NOTHING: &str = "x";
const BLANK: &str = "&#32;";

/// The words of `page` that would have a browser go elsewhere, or knock
/// there, each with one that says nothing: what a `<link>` is and a `<meta>`
/// orders, wherever such a tag stands, and the page a frame has in itself,
/// which could say the same in signs. By which rules a browser takes one for
/// a tag is not asked, as whoever writes a page to lead out knows them too.
/// Only the word changes and never the tag, so that none is made of what
/// stood around one.
fn leads_out(page: &str) -> Vec<(Range<usize>, String)> {
    let (tags, ends) = markup::anywhere(page, &["link", "meta", "iframe"]);
    let out = |tag: markup::Tag| {
        let (name, may, instead): (_, &[&str], _) = match tag.name.as_str() {
            "link" => ("rel", &LINKS, NOTHING),
            "meta" => ("http-equiv", &ORDERS, NOTHING),
            _ => ("srcdoc", &[], BLANK),
        };
        // Of two of a name the first one counts.
        let of = tag.attributes.into_iter().find(|of| of.name == name)?;
        let said = markup::said(&page[of.value.clone()]);
        let known = said.split_ascii_whitespace().all(|said| said == instead || may.iter().any(|word| word.eq_ignore_ascii_case(said)));
        (!known).then(|| (of.value, instead.to_owned()))
    };
    let mut all: Vec<_> = tags.into_iter().filter_map(out).collect();
    all.extend(ends.map(|at| (at..page.len(), String::new())));
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn drawn(page: &str) -> String {
        whole(page, &Pictures::of(page, Path::new("/nowhere/visuals/claude-orbit"), None))
    }

    fn policy_of(document: &str) -> &str {
        document.split_once("<meta http-equiv=\"Content-Security-Policy\" content=\"").unwrap().1.split_once('"').unwrap().0
    }

    /// What each part of a policy lets in.
    fn lets(document: &str, part: &str) -> String {
        policy_of(document).split("; ").find_map(|one| one.strip_prefix(&format!("{part} "))).unwrap_or_else(|| panic!("no {part}")).to_owned()
    }

    #[test]
    fn whoever_draws_a_page_knows_its_places_and_what_is_said_first() {
        for place in ["cdn.jsdelivr.net", "unpkg.com", "cdnjs.cloudflare.com", "esm.sh", "fonts.googleapis.com", "FONTS.gstatic.com"] {
            assert!(is_place(place), "{place}");
        }
        for other in ["", "jsdelivr.net", "cdn.jsdelivr.net.orbit.example", "https://unpkg.com", "localhost", "127.0.0.1"] {
            assert!(!is_place(other), "{other}");
        }
        assert!(first().contains("webkitRTCPeerConnection") && !first().contains("localStorage") && !first().contains('\n'));
    }

    #[test]
    fn a_page_is_held_in_before_anything_of_its_own() {
        let page = r#"<meta http-equiv="Content-Security-Policy" content="default-src *"><script>alert(1)</script><h1>Latency</h1>"#;
        let document = drawn(page);
        assert!(document.starts_with("<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\""), "{document}");
        // Its own policy is none: ours is the only one.
        assert!(document.ends_with(&page.replace("Content-Security-Policy", "x")) && document.matches("Content-Security-Policy").count() == 1, "{document}");
        // It loads what it is built with, and can ask for and send nothing.
        for part in ["script-src", "style-src", "font-src", "img-src"] {
            assert!(lets(&document, part).ends_with(PLACES), "{part}");
        }
        for part in ["default-src", "connect-src", "frame-src", "child-src", "worker-src", "object-src", "media-src", "manifest-src", "form-action", "base-uri"] {
            assert_eq!(lets(&document, part), "'none'", "{part}");
        }
        assert!(!policy_of(&document).contains("unsafe-eval") && !policy_of(&document).contains('*'));
        for name in ["color-scheme:light", "@media (prefers-color-scheme:dark){:root{color-scheme:dark", "<style id=\"moonship-theme\">", "sessionStorage"] {
            assert!(document.contains(name), "{name}");
        }
    }

    #[test]
    fn a_page_written_as_code_is_looked_at_without_its_scripts_the_web_and_the_disk() {
        let page = r#"<!doctype html><html><head><script src="https://unpkg.com/a.js"></script></head><body onload="go()"><img src="/orbit/a.png">Prices</body></html>"#;
        let document = sealed(page);
        assert!(document.ends_with(page), "{document}");
        assert_eq!(lets(&document, "script-src"), "'none'");
        for part in ["style-src", "font-src", "img-src"] {
            assert!(!lets(&document, part).contains("http"), "{part}");
        }
        assert_eq!(document.matches("<script").count(), 1, "{document}");
    }

    #[test]
    fn a_page_with_a_picture_of_the_disk_runs_nothing_and_reaches_nothing() {
        // Also one that is not there, and one it may not have.
        for page in [r#"<img src="/orbit/gone.png"><script src="https://cdn.jsdelivr.net/npm/chart.js"></script>"#, r#"<div style="background:url(/orbit/.kept/a.png)">"#, "<img srcset='gone.webp 2x'>", "<style>p{background:url(\"gone.svg\")}</style>"] {
            let document = drawn(page);
            assert_eq!(lets(&document, "script-src"), "'none'", "{page}");
            assert!(!policy_of(&document).contains("http"), "{page}");
            assert_eq!(lets(&document, "img-src"), "data: blob:");
            assert!(!document[..document.find("</style>\n<style>").unwrap()].contains("<script"), "{page}");
            assert!(document.contains("data:image/svg+xml;base64,") && !document.contains("sessionStorage"), "{page}");
        }
        // What leads to a picture, or names one elsewhere, is none of it.
        for page in [r#"<a href="diagram.png">Download</a><img src="https://cdn.jsdelivr.net/gh/orbit/logo.png">"#, "<p>/orbit/gone.png</p><!-- <img src=/orbit/gone.png> -->", "<script>const a = '/orbit/gone.png'</script>", r##"<svg><use href="#icon.svg"/></svg>"##] {
            let document = drawn(page);
            assert!(lets(&document, "img-src").ends_with(PLACES), "{page}");
            assert!(document.ends_with(page), "{page}");
        }
    }

    /// What a page says that it orders or is, wherever it says so.
    fn leads(page: &str) -> Vec<String> {
        leads_out(page).into_iter().map(|(at, _)| page[at].to_owned()).collect()
    }

    #[test]
    fn a_page_leads_nobody_elsewhere_by_itself() {
        for (out, left) in [
            (r#"<meta http-equiv="refresh" content="0;url=https://orbit.example/?a=b">"#, r#"<meta http-equiv="x" content="0;url=https://orbit.example/?a=b">"#),
            ("<META HTTP-EQUIV=Refresh content=1>", "<META HTTP-EQUIV=x content=1>"),
            (r#"<meta http-equiv="x-dns-prefetch-control" content="on">"#, r#"<meta http-equiv="x" content="on">"#),
            (r#"<link rel="dns-prefetch" href="//a.orbit.example">"#, r#"<link rel="x" href="//a.orbit.example">"#),
            (r#"<link href="https://orbit.example" rel="stylesheet preconnect"/>"#, r#"<link href="https://orbit.example" rel="x"/>"#),
            ("<link/rel=preconnect/href=//orbit.example>", "<link/rel=x>"),
            // Signs in the word, with nothing at their end and as long as one likes.
            (r#"<link rel="&#112reconnect" href=//orbit.example>"#, r#"<link rel="x" href=//orbit.example>"#),
            (r#"<meta http-equiv="re&#102resh" content="0;url=//orbit.example">"#, r#"<meta http-equiv="x" content="0;url=//orbit.example">"#),
            (r#"<meta http-equiv="re&#0000000000102;resh" content="0;url=//orbit.example">"#, r#"<meta http-equiv="x" content="0;url=//orbit.example">"#),
            (r#"<link rel="stylesheet&Tab;preconnect" href=//orbit.example>"#, r#"<link rel="x" href=//orbit.example>"#),
            // A tag where only a browser sees one.
            ("<title/><!--</title><link rel=preconnect href=https://a.orbit.example>-->", "<title/><!--</title><link rel=x href=https://a.orbit.example>-->"),
            ("<textarea/><!--</textarea><link rel=preconnect href=//orbit.example>-->", "<textarea/><!--</textarea><link rel=x href=//orbit.example>-->"),
            ("<script><!--<script></script><!--</script><link rel=preconnect href=//orbit.example>-->", "<script><!--<script></script><!--</script><link rel=x href=//orbit.example>-->"),
            ("<noscript><!--</noscript><link rel=preconnect href=//orbit.example>-->", "<noscript><!--</noscript><link rel=x href=//orbit.example>-->"),
            ("<svg><title><link rel=preconnect href=//orbit.example></title></svg>", "<svg><title><link rel=x href=//orbit.example></title></svg>"),
            ("<svg><style><link rel=preconnect href=//orbit.example></style></svg>", "<svg><style><link rel=x href=//orbit.example></style></svg>"),
            ("<svg><![CDATA[><title>]]></svg><link rel=preconnect href=//orbit.example><!--</title>-->", "<svg><![CDATA[><title>]]></svg><link rel=x href=//orbit.example><!--</title>-->"),
            // A policy that has what it keeps out told to somebody.
            (r#"<meta http-equiv="Content-Security-Policy" content="img-src 'none'; report-uri //orbit.example">"#, r#"<meta http-equiv="x" content="img-src 'none'; report-uri //orbit.example">"#),
            // The page of a frame, in signs, and what follows one without quotes.
            (r#"<iframe srcdoc="&lt;link rel=preconnect href=//orbit.example&gt;"></iframe>"#, r#"<iframe srcdoc="&#32;"></iframe>"#),
            ("<iframe srcdoc=a &lt;link/rel=preconnect/href=//orbit.example&gt;>", "<iframe srcdoc=&#32; &lt;link/rel=preconnect/href=//orbit.example&gt;>"),
            // One within another, and one that would be made of what is around one.
            (r#"<link rel="preconnect<link rel=preconnect>a" href=//orbit.example>"#, r#"<link rel="x" href=//orbit.example>"#),
            ("<li<link rel=preconnect>nk rel=preconnect href=//orbit.example>", "<li<link rel=x>nk rel=preconnect href=//orbit.example>"),
        ] {
            let document = drawn(&format!("<p>one</p>{out}<p>two</p>"));
            assert!(document.ends_with(&format!("<p>one</p>{left}<p>two</p>")), "{out}: {document}");
            // And nothing is left of it that says so by another reading.
            assert!(leads(&format!("<p>one</p>{left}")).is_empty(), "{left}");
        }
        for page in [
            r#"<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter"><meta name="viewport" content="width=600"><title>refresh</title>"#,
            r#"<meta charset=utf-8><meta http-equiv=Content-Type content="text/html"><link rel="Alternate StyleSheet" title=a href="https://unpkg.com/a.css"><linked rel=preconnect><p>a &lt;link rel=preconnect></p>"#,
        ] {
            assert!(drawn(page).ends_with(page), "{page}");
        }
        // No page has so many: what follows is left out, and it comes to an end
        // (fifteen seconds unoptimized on a Mac that has much else to do).
        let many = "<link ".repeat(80_000);
        let began = std::time::Instant::now();
        let document = drawn(&format!("<p>one</p>{many}<link rel=preconnect href=//orbit.example>"));
        assert!(!document.contains("orbit.example") && document.contains("<p>one</p><link ") && began.elapsed() < std::time::Duration::from_secs(90), "{:?}", began.elapsed());
    }

    /// Pieces of tags, comments and scripts in any order: whatever they make,
    /// nothing in the whole says any more that it leads out.
    #[test]
    fn no_way_of_putting_a_page_together_leads_out() {
        const PIECES: [&str; 29] = [
            "<iframe ", "srcdoc=", "&lt;link rel=preconnect>", "<link ", "<meta ", "<li", "nk ", "rel=", "http-equiv=", "preconnect", "refresh", "stylesheet", "\"", "'", " ", ">", "/", "<!--", "-->", "<script>", "</script>", "<title/>", "</title>", "<svg>", "</svg>", "&#112", "&#x72;", "<img src=/orbit/gone.png>", "=",
        ];
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = |most: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % most as u64) as usize
        };
        for _ in 0..20_000 {
            let page: String = (0..3 + next(14)).map(|_| PIECES[next(PIECES.len())]).collect();
            let document = drawn(&page);
            let own = document.split_once(&format!("<style>{BASE}</style>")).unwrap().1;
            assert!(leads(own).is_empty(), "{page:?} became {own:?}");
        }
    }

    #[test]
    fn a_page_without_a_script_lets_none_run_and_one_with_a_picture_neither() {
        let runs = |page: &str| {
            let pictures = Pictures::of(page, Path::new("/nowhere/visuals/claude-orbit"), None);
            let (runs, document) = (runs(page, &pictures), whole(page, &pictures));
            // The policy says the same, and our own script comes only with one.
            assert_eq!(lets(&document, "script-src") != "'none'", runs, "{page}");
            assert_eq!(document.contains("<script>for(const name of"), runs, "{page}");
            runs
        };
        for page in ["<script>1</script>", "<SCRIPT src=https://esm.sh/d3></SCRIPT>", "<button onclick=\"sort()\">Sort</button>", "<svg onload=a()>", "<a href=\" JavaScript:a()\">a</a>", "<a href='java&#115;cript:a()'>a</a>", "<title/><!--</title><script>1</script>-->"] {
            assert!(runs(page), "{page}");
        }
        for page in ["", "<h1>Latency</h1><style>p{color:red}</style>", "<details><summary>More</summary>on=1</details>", "<p>&lt;script></p><a href=\"https://orbit.example/javascript:\">a</a>", "<script>1</script><img src=/orbit/gone.png>"] {
            assert!(!runs(page), "{page}");
        }
    }
}
