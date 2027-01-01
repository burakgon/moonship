//! The pages servers bring for their tools: one that has such a page names it
//! in its list of tools (`_meta.ui.resourceUri`, a `ui://` address of its
//! own), and gives it as any other of its files. It is read as the server is
//! tried, with the tools, and kept here by what is in it. So a chat that
//! shows one starts no server and asks none.
//!
//! What a page may do says whoever draws it (`chat::visuals`): it takes from
//! the web what any page in an answer may. One that says it needs another
//! place would stand there without what it is for, and is not kept.

use super::{List, Tool};
use crate::chat::js::J;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

/// What a page of a server's is, among its files, and what says to a server
/// that this is known here.
pub const TYPE: &str = "text/html;profile=mcp-app";
const KNOWN_AS: &str = "io.modelcontextprotocol/ui";
/// The largest page, how many of one server are kept, and how long one stays
/// that no server in the list has any more.
pub const LARGEST: usize = 2 << 20;
const MOST: usize = 16;
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const FOLDER: &str = "mcp-apps";
/// How the name of one ends.
pub const ENDS: &str = ".app";

/// What this Moonship says a client can: such pages, beside nothing.
pub fn can() -> J {
    J::obj().with("extensions", J::obj().with(KNOWN_AS, J::obj().with("mimeTypes", J::Arr(vec![J::from(TYPE)]))))
}

/// Where a server has the page of `tool`, as it lists that.
pub fn address(tool: &J) -> Option<&str> {
    let meta = tool.get("_meta")?;
    let address = meta.get("ui").and_then(|ui| ui.str("resourceUri")).or_else(|| meta.str("ui/resourceUri"))?;
    (address.starts_with("ui://") && address.len() <= 4096).then_some(address)
}

/// Whether `tool` is there for its server's own pages alone, and no agent has
/// it.
pub fn is_for_pages(tool: &J) -> bool {
    let whose = tool.get("_meta").and_then(|meta| meta.get("ui")).and_then(|ui| ui.get("visibility"));
    whose.is_some_and(|whose| matches!(whose, J::Arr(all) if !all.is_empty() && !all.iter().any(|one| one.as_str() == Some("model"))))
}

/// Whether the pages of its server may call `tool`: any may, but one that is
/// there for the agent alone.
pub fn is_open_to_pages(tool: &J) -> bool {
    let whose = tool.get("_meta").and_then(|meta| meta.get("ui")).and_then(|ui| ui.get("visibility"));
    whose.is_none_or(|whose| matches!(whose, J::Arr(all) if all.is_empty() || all.iter().any(|one| one.as_str() == Some("app"))))
}

/// The page at `address` in what a server answered as it was read.
fn page(read: &J, address: &str) -> Option<String> {
    let of = read.arr("contents").iter().find(|of| of.str("uri").is_none_or(|uri| uri == address))?;
    let kind = of.str("mimeType").unwrap_or(TYPE).replace(' ', "").to_ascii_lowercase();
    if !kind.starts_with("text/html") {
        return None;
    }
    let words = match of.str("text") {
        Some(words) => words.to_owned(),
        None => String::from_utf8(crate::resume::base64(of.str("blob")?.as_bytes())?).ok()?,
    };
    let needs = of.get("_meta").and_then(|meta| meta.get("ui")).and_then(|ui| ui.get("csp"));
    let elsewhere = |key: &str| needs.is_some_and(|needs| needs.arr(key).iter().filter_map(J::as_str).any(|place| !place.strip_prefix("https://").is_some_and(|host| key == "resourceDomains" && crate::chat::visuals::is_place(host.trim_end_matches('/')))));
    let whole = !words.trim().is_empty() && words.len() <= LARGEST && !words.contains('\0');
    (whole && !["connectDomains", "resourceDomains", "frameDomains"].into_iter().any(elsewhere)).then_some(words)
}

/// Reads and keeps the pages of `tools`, which are at `at`: each by the number
/// of its tool. `read` asks the server for one; none where it cannot be asked
/// any more.
pub fn come(tools: &mut [Tool], at: &[(usize, String)], mut read: impl FnMut(&str) -> Option<J>) {
    let mut had: HashMap<&str, String> = HashMap::new();
    for (tool, address) in at {
        if !had.contains_key(address.as_str()) {
            if had.len() == MOST {
                continue;
            }
            let Some(answer) = read(address) else { return };
            had.insert(address, page(&answer, address).and_then(|page| keep(&page)).unwrap_or_default());
        }
        if let Some(tool) = tools.get_mut(*tool) {
            tool.app = had[address.as_str()].clone();
        }
    }
}

pub(crate) fn folder() -> Option<PathBuf> {
    // Each test has its own, and takes it away.
    if cfg!(test) { Some(std::env::temp_dir().join(format!("ms-mcp-apps-{}-{:?}", std::process::id(), std::thread::current().id()))) } else { crate::chat::state_folder().map(|state| state.join(FOLDER)) }
}

/// Keeps `page`, and says its name: another page has another.
pub fn keep(page: &str) -> Option<String> {
    let folder = folder()?;
    let name = crate::sys::sha256(page.as_bytes())[..16].iter().fold(String::new(), |name, b| format!("{name}{b:02x}")) + ENDS;
    let path = folder.join(&name);
    if std::fs::metadata(&path).is_ok_and(|there| there.len() == page.len() as u64) {
        return Some(name);
    }
    std::os::unix::fs::DirBuilderExt::mode(std::fs::DirBuilder::new().recursive(true), 0o700).create(&folder).ok()?;
    let new = folder.join(format!("{name}.{}", std::process::id()));
    // By its length alone it is taken for that page from then on.
    std::fs::write(&new, page).and_then(|()| crate::restore::place(&new, &path)).ok()?;
    Some(name)
}

/// The page that is kept as `name`.
pub fn kept(name: &str) -> Option<String> {
    is_name(name).then_some(())?;
    std::fs::read_to_string(folder()?.join(name)).ok()
}

pub fn is_name(name: &str) -> bool {
    name.strip_suffix(ENDS).is_some_and(|hash| hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// Lets go of the pages no server of `list` has any more, a while after they
/// came; of none while an entry does not read, which may have some.
pub fn sweep(list: &List) {
    if !list.unread.is_empty() {
        return;
    }
    let has = |name: &str| list.servers.iter().filter_map(|server| server.tried.as_ref()).any(|tried| tried.tools.iter().any(|tool| tool.app == name));
    for file in folder().and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten() {
        let old = file.metadata().and_then(|about| about.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEPT));
        if old && !has(&file.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// An agent's name for a server or a tool: some write another sign for what
/// is no letter, digit or hyphen in it.
pub(super) fn called(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c.to_ascii_lowercase() } else { '_' }).collect()
}

/// The pages of the servers in the list, by what an agent calls server and
/// tool, and which list they are of.
type Pages = (Option<SystemTime>, HashMap<(String, String), String>);

/// The page that `tool` of `server` has, as an agent names both.
pub fn of(server: &str, tool: &str) -> Option<String> {
    static HERE: Mutex<Option<Pages>> = Mutex::new(None);
    let path = super::path()?;
    // None of a list there is none of.
    let written = std::fs::metadata(&path).and_then(|about| about.modified()).ok();
    written?;
    let mut here = HERE.lock().unwrap_or_else(PoisonError::into_inner);
    if here.as_ref().is_none_or(|(at, _)| *at != written) {
        // One that cannot be read now is asked for again.
        *here = Some((written, pages(&super::read_at(&path).ok()?)));
    }
    here.as_ref()?.1.get(&(called(server), called(tool))).cloned()
}

fn pages(list: &List) -> HashMap<(String, String), String> {
    let of = |server: &super::Server| {
        let name = called(&server.name);
        let tools = server.tried.iter().flat_map(|tried| &tried.tools).filter(|tool| is_name(&tool.app));
        tools.map(|tool| ((name.clone(), called(&tool.name)), tool.app.clone())).collect::<Vec<_>>()
    };
    list.servers.iter().flat_map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> J {
        J::parse(text).unwrap()
    }

    #[test]
    fn a_tool_names_its_page_in_either_way_and_only_one_of_its_server() {
        for (tool, is) in [
            (r#"{"_meta":{"ui":{"resourceUri":"ui://orbit/map"}}}"#, Some("ui://orbit/map")),
            (r#"{"_meta":{"ui/resourceUri":"ui://orbit/old"}}"#, Some("ui://orbit/old")),
            (r#"{"_meta":{"ui":{"resourceUri":"https://orbit.example/map"}}}"#, None),
            (r#"{"name":"look"}"#, None),
        ] {
            assert_eq!(address(&read(tool)), is, "{tool}");
        }
        assert!(is_for_pages(&read(r#"{"_meta":{"ui":{"visibility":["app"]}}}"#)));
        for theirs in [r#"{"_meta":{"ui":{"visibility":["model","app"]}}}"#, r#"{"_meta":{"ui":{}}}"#, "{}"] {
            assert!(!is_for_pages(&read(theirs)) && is_open_to_pages(&read(theirs)), "{theirs}");
        }
        assert!(!is_open_to_pages(&read(r#"{"_meta":{"ui":{"visibility":["model"]}}}"#)));
    }

    #[test]
    fn a_page_is_read_as_words_or_signs_and_not_where_it_needs_what_no_page_has() {
        let of = |more: &str| page(&read(&format!(r#"{{"contents":[{{"uri":"ui://orbit/map",{more}}}]}}"#)), "ui://orbit/map");
        let words = r#""mimeType":"text/html;profile=mcp-app","text":"<p>Map</p>""#;
        assert_eq!(of(words).as_deref(), Some("<p>Map</p>"));
        assert_eq!(of(r#""mimeType":"text/html; profile=mcp-app","blob":"PHA+TWFwPC9wPg==""#).as_deref(), Some("<p>Map</p>"));
        assert_eq!(of(r#""mimeType":"image/png","blob":"PHA+""#), None);
        assert_eq!(of(&format!(r#"{words},"_meta":{{"ui":{{"csp":{{"resourceDomains":["https://unpkg.com"]}}}}}}"#)).as_deref(), Some("<p>Map</p>"));
        for needs in [r#"{"resourceDomains":["https://tiles.orbit.example"]}"#, r#"{"connectDomains":["https://unpkg.com"]}"#, r#"{"frameDomains":["https://orbit.example"]}"#] {
            assert_eq!(of(&format!(r#"{words},"_meta":{{"ui":{{"csp":{needs}}}}}"#)), None, "{needs}");
        }
    }

    #[test]
    fn a_page_two_tools_have_is_asked_for_once_and_kept_by_what_is_in_it() {
        let mut tools = vec![Tool { name: "a".into(), ..Tool::default() }, Tool { name: "b".into(), ..Tool::default() }, Tool { name: "c".into(), ..Tool::default() }];
        let at = [(0, "ui://orbit/map".to_owned()), (1, "ui://orbit/gone".to_owned()), (2, "ui://orbit/map".to_owned())];
        let mut asked = vec![];
        come(&mut tools, &at, |address| {
            asked.push(address.to_owned());
            Some(if address.ends_with("map") { read(r#"{"contents":[{"uri":"ui://orbit/map","text":"<p>One of a test</p>"}]}"#) } else { J::Null })
        });
        assert_eq!(asked, ["ui://orbit/map", "ui://orbit/gone"]);
        assert!(is_name(&tools[0].app) && tools[0].app == tools[2].app && tools[1].app.is_empty(), "{tools:?}");
        assert_eq!(kept(&tools[0].app).as_deref(), Some("<p>One of a test</p>"));
        assert_eq!(kept("../../etc/hosts"), None);
        std::fs::remove_dir_all(folder().unwrap()).unwrap();
    }
}
