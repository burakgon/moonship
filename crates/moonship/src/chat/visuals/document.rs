//! A page as whoever draws it gets it: whole, ready for a view of the web,
//! with what holds it in before anything of its own. Nobody adds to it.
//!
//! What a page may do is said by its policy, which the page can only make
//! tighter: scripts, styles, fonts and pictures of its own or from the six
//! places that keep them for everybody, and nothing else. It can ask for
//! nothing, send nothing and hold no other page. One with a picture of this
//! computer in it is sealed: no script runs, and it reaches no place at all.
use super::{colours, markup::{self, Part}, pictures::Pictures};
use crate::app::theme;
use std::ops::Range;

const PLACES: &str = "https://cdn.jsdelivr.net https://unpkg.com https://cdnjs.cloudflare.com https://esm.sh https://fonts.googleapis.com https://fonts.gstatic.com";

fn policy(sealed: bool) -> String {
    let from = if sealed { "data: blob:".to_owned() } else { format!("data: blob: {PLACES}") };
    let scripts = if sealed { "'none'".to_owned() } else { format!("'unsafe-inline' {from}") };
    format!(
        "default-src 'none'; script-src {scripts}; style-src 'unsafe-inline' {from}; font-src {from}; img-src {from}; connect-src 'none'; frame-src 'none'; child-src 'none'; worker-src 'none'; object-src 'none'; media-src 'none'; manifest-src 'none'; form-action 'none'; base-uri 'none'; webrtc 'block'"
    )
}

/// The page's own words stand on the ground of the conversation, as its
/// answers do.
const BASE: &str = "html{background:var(--background);color:var(--foreground);font:14px/1.5 var(--font-sans);-webkit-text-size-adjust:100%}body{margin:0}code,pre,kbd,samp{font-family:var(--font-mono)}";

/// What a page keeps lasts as long as it is open: it has no store of its own,
/// and asking for one would end its script. And its policy says nothing of
/// what browsers have for calls, which would reach any place.
const FIRST: &str = r#"for(const name of["RTCPeerConnection","webkitRTCPeerConnection"])try{Object.defineProperty(window,name,{value:undefined})}catch{}
for(const name of["localStorage","sessionStorage"])try{const kept=new Map,does={getItem:key=>kept.get(`${key}`)??null,setItem:(key,value)=>void kept.set(`${key}`,`${value}`),removeItem:key=>void kept.delete(`${key}`),clear:()=>kept.clear(),key:at=>[...kept.keys()][at]??null};Object.defineProperty(window,name,{configurable:true,value:new Proxy(does,{get:(_,key)=>key==="length"?kept.size:Object.hasOwn(does,key)?does[key]:kept.get(key),set:(_,key,value)=>(kept.set(key,`${value}`),true),has:(_,key)=>key==="length"||Object.hasOwn(does,key)||kept.has(key),deleteProperty:(_,key)=>(kept.delete(key),true),ownKeys:()=>[...kept.keys()],getOwnPropertyDescriptor:(_,key)=>kept.has(key)?{value:kept.get(key),writable:true,enumerable:true,configurable:true}:undefined})})}catch{}"#;

/// The whole document of `page`, with its `pictures` in it.
pub fn whole(page: &str, pictures: &Pictures) -> String {
    let sealed = pictures.any();
    let mut changes = pictures.filled();
    changes.extend(leads_out(page).into_iter().map(|at| (at, String::new())));
    changes.sort_by_key(|(at, _)| at.start);
    let more: usize = changes.iter().map(|(_, with)| with.len()).sum();
    let mut all = String::with_capacity(page.len() + more + (8 << 10));
    let (light, dark) = (colours::of(&theme::LIGHT), colours::of(&theme::DARK));
    all.push_str("<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
    all.push_str(&format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{}\">\n", policy(sealed)));
    all.push_str("<meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">\n<meta name=\"referrer\" content=\"no-referrer\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    all.push_str(&format!("<style id=\"moonship-theme\">{light}@media (prefers-color-scheme:dark){{{dark}}}</style>\n<style>{BASE}</style>\n"));
    if !sealed {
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

/// The tags of `page` that would have a browser go elsewhere, or knock
/// there: its policy says nothing of them.
fn leads_out(page: &str) -> Vec<Range<usize>> {
    let out = |part: Part| {
        let Part::Tag(tag) = part else { return None };
        let says = |name: &str, words: &[&str]| {
            let value = tag.attributes.iter().find(|of| of.name == name).map(|of| markup::said(&page[of.value.clone()]));
            value.is_some_and(|value| value.split_ascii_whitespace().any(|said| words.iter().any(|word| word.eq_ignore_ascii_case(said))))
        };
        let out = match tag.name.as_str() {
            "link" => says("rel", &["dns-prefetch", "preconnect", "prefetch", "prerender"]),
            "meta" => says("http-equiv", &["refresh", "x-dns-prefetch-control", "set-cookie"]),
            _ => false,
        };
        out.then_some(tag.at)
    };
    markup::parts(page).filter_map(out).collect()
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
    fn a_page_is_held_in_before_anything_of_its_own() {
        let page = r#"<meta http-equiv="Content-Security-Policy" content="default-src *"><script>alert(1)</script><h1>Latency</h1>"#;
        let document = drawn(page);
        assert!(document.starts_with("<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\""), "{document}");
        assert!(document.ends_with(page), "{document}");
        assert_eq!(document.find("Content-Security-Policy"), document.find(policy_of(&document)).map(|at| at - "Content-Security-Policy\" content=\"".len()));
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
        for page in [r#"<a href="diagram.png">Download</a><link rel="icon" href="icon.png"><img src="https://cdn.jsdelivr.net/gh/orbit/logo.png">"#, "<p>/orbit/gone.png</p><!-- <img src=/orbit/gone.png> -->", "<script>const a = '/orbit/gone.png'</script>", r##"<svg><use href="#icon.svg"/></svg>"##] {
            let document = drawn(page);
            assert!(lets(&document, "script-src").ends_with(PLACES), "{page}");
            assert!(document.ends_with(page), "{page}");
        }
    }

    #[test]
    fn a_page_leads_nobody_elsewhere_by_itself() {
        for out in [
            r#"<meta http-equiv="refresh" content="0;url=https://orbit.example/?a=b">"#,
            "<META HTTP-EQUIV=Refresh content=1>",
            r#"<meta http-equiv="re&#102;resh" content="0;url=//orbit.example">"#,
            r#"<meta http-equiv="x-dns-prefetch-control" content="on">"#,
            r#"<link rel="dns-prefetch" href="//a.orbit.example">"#,
            r#"<link href="https://orbit.example" rel="stylesheet preconnect"/>"#,
        ] {
            let document = drawn(&format!("<p>one</p>{out}<p>two</p>"));
            assert!(document.ends_with("<p>one</p><p>two</p>"), "{out}: {document}");
        }
        let page = r#"<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter"><meta name="viewport" content="width=600"><title>refresh</title>"#;
        assert!(drawn(page).ends_with(page));
    }
}
