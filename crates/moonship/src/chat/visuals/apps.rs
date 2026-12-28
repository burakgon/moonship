//! What a tool of an MCP server gave, in the page its server brings for it
//! (`mcp_list::apps`): a file among the pages of the conversation, shown as
//! any of these is and under the same rules. In the file stand the name of the
//! server's page, which lies beside it once however often it is shown, and
//! what the tool was given and gave, with a script that hands both to the page
//! in the way such pages know (`apps.js`). Beside looking at them the page can
//! ask for tools of its server, and for nothing else: whoever draws it hands
//! that on, and the chat says whether they are called (`talk::page_tools`).
use super::super::js::J;
use super::{line, state};
use crate::mcp_list::apps;
use crate::sys::document::read as opened_in;
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const HOST: &str = include_str!("apps.js");
const BEGINS: &str = "<!--moonship-app ";
const ENDS: &str = "-->";
/// The most that a tool was given and gave, for a page that is shown.
const MOST: usize = 384 << 10;

/// What a tool with a page of its own was given, and gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Call {
    pub server: String,
    pub tool: String,
    pub given: J,
    /// As the protocol has it: `content`, `structuredContent`, `_meta`.
    pub result: J,
}

impl Call {
    /// Of a tool as Claude Code names it, `mcp__SERVER__TOOL`, by what stands
    /// in its result and what is told beside that. None of any other tool, nor
    /// of one whose server brings no page.
    pub fn of_claude(name: &str, input: &J, content: Option<&J>, beside: Option<&J>) -> Option<Call> {
        let (server, tool) = name.strip_prefix("mcp__")?.split_once("__")?;
        apps::of(server, tool)?;
        let words = |text: &str| J::Arr(vec![J::obj().with("type", "text").with("text", text)]);
        let content = match content {
            Some(J::Str(text)) => words(text),
            Some(J::Arr(parts)) => J::Arr(parts.iter().filter_map(block).collect()),
            _ => J::Arr(Vec::new()),
        };
        Some(Call { server: server.to_owned(), tool: tool.to_owned(), given: input.clone(), result: result(content, beside) })
    }

    /// Of one as Codex tells it, with its result as the protocol has it.
    pub fn of_codex(item: &J) -> Option<Call> {
        let (server, tool) = (item.str("server")?, item.str("tool")?);
        let told = item.get("result").filter(|told| matches!(told, J::Obj(_)))?;
        apps::of(server, tool)?;
        let content = J::Arr(told.arr("content").iter().filter_map(block).collect());
        Some(Call { server: server.to_owned(), tool: tool.to_owned(), given: item.get("arguments").cloned().unwrap_or_default(), result: result(content, Some(told)) })
    }

    /// Puts it into a page of the conversation `session` of `agent`: the line
    /// that shows it.
    pub fn shown(&self, agent: &str, session: &str) -> Option<String> {
        if !crate::settings::current().chat_pages {
            return None;
        }
        let page = apps::of(&self.server, &self.tool)?;
        let folder = super::made(&state()?, agent, session)?;
        self.put(&folder, &page)
    }

    /// The item that shows the page of step `step`, by its line. By `app` who
    /// draws it knows that it may call tools of its server (0.53).
    pub fn item(&self, step: &str, line: &str) -> J {
        let id: String = step.chars().take(56).collect();
        let app = J::obj().with("server", self.server.as_str()).with("tool", self.tool.as_str());
        J::obj().with("id", format!("{id}-app")).with("kind", "text").with("text", line).with("app", app)
    }

    fn put(&self, folder: &Path, page: &str) -> Option<String> {
        let held = File::open(folder).ok()?;
        // Once for all it is shown with.
        if opened_in(&held, page).is_err() {
            super::taken::add(&held, page, apps::kept(page)?.as_bytes()).ok()?;
        }
        let words = self.words(page)?;
        let file = super::taken::put(&held, &super::taken::stem(&self.tool), "html", words.as_bytes()).ok()?;
        Some(line::written(&file, &line::title(&format!("{} · {}", self.server, self.tool))))
    }

    /// The words of its file.
    fn words(&self, page: &str) -> Option<String> {
        let given = if matches!(self.given, J::Obj(_)) { self.given.clone() } else { J::obj() };
        let call = J::obj().with("given", given).with("result", self.result.clone());
        // No sign in it ends the script it stands in, or begins a tag.
        let word = |it: &J| it.text().replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
        let words = format!("{BEGINS}{page}{ENDS}\n<script>{HOST}({}, {}, {})</script>\n", word(&J::from(self.tool.as_str())), word(&J::from(env!("CARGO_PKG_VERSION"))), word(&call));
        (words.len() <= MOST + HOST.len()).then_some(words)
    }
}

/// A part of a result, where it is one that such a page takes: it refuses the
/// whole for one it does not know.
fn block(part: &J) -> Option<J> {
    let has = |keys: &[&str]| keys.iter().all(|key| part.str(key).is_some());
    let takes = match part.str("type")? {
        "text" => has(&["text"]),
        "image" | "audio" => has(&["data", "mimeType"]),
        "resource_link" => has(&["uri", "name"]),
        "resource" => part.get("resource").is_some_and(|of| of.str("uri").is_some() && (of.str("text").is_some() || of.str("blob").is_some())),
        _ => false,
    };
    takes.then(|| part.clone())
}

fn result(content: J, beside: Option<&J>) -> J {
    let mut result = J::obj().with("content", content);
    for key in ["structuredContent", "_meta"] {
        if let Some(more) = beside.and_then(|beside| beside.get(key)).filter(|more| matches!(more, J::Obj(_))) {
            result.set(key, more.clone());
        }
    }
    result
}

/// The words of a file in the folder `held`, whole: with the page of a server
/// in them, where they name one. None where that is not there.
pub(super) fn whole(words: String, held: &File) -> Option<String> {
    let Some(name) = words.strip_prefix(BEGINS).and_then(|rest| Some(rest.split_once(ENDS)?.0)) else { return Some(words) };
    apps::is_name(name).then_some(())?;
    let opened = opened_in(held, name).ok()?;
    opened.metadata().ok().filter(|there| there.is_file() && there.nlink() == 1 && there.len() <= apps::LARGEST as u64)?;
    let mut page = String::new();
    opened.take(apps::LARGEST as u64).read_to_string(&mut page).ok()?;
    let after = words.split_once('\n').map_or("", |(_, after)| after);
    Some(format!("{after}{page}"))
}

/// The result of a tool that a page called itself (0.53), as such a page takes
/// it. None where it is no result, as of one that asks for something first.
pub fn given_back(told: &J) -> Option<J> {
    if told.get("content").is_none() && told.get("structuredContent").is_none() {
        return None;
    }
    let result = result(J::Arr(told.arr("content").iter().filter_map(block).collect()), Some(told));
    Some(if told.flag("isError") { result.with("isError", true) } else { result })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(result: &str) -> Call {
        Call { server: "orbit".into(), tool: "show_map".into(), given: J::parse(r#"{"near":"</script><b>"}"#).unwrap(), result: J::parse(result).unwrap() }
    }

    #[test]
    fn a_page_of_a_server_is_there_once_and_whole_with_what_its_tool_gave() {
        let folder = std::env::temp_dir().join(format!("ms-visual-apps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let page = apps::keep("<!doctype html><html><head><title>Map</title></head><body>Map</body></html>").unwrap();
        let first = call(r#"{"content":[{"type":"text","text":"Two places."}],"structuredContent":{"places":["a","b"]}}"#).put(&folder, &page).unwrap();
        let second = call(r#"{"content":[]}"#).put(&folder, &page).unwrap();
        assert_ne!(first, second);
        let shown = line::named(&first).unwrap();
        assert_eq!(shown.title, "orbit · show_map");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 3);
        // Told again, as a record is read again, it is the same.
        assert_eq!(call(r#"{"content":[]}"#).put(&folder, &page).unwrap(), second);
        let held = File::open(&folder).unwrap();
        let words = std::fs::read_to_string(folder.join(&shown.file)).unwrap();
        let all = whole(words.clone(), &held).unwrap();
        assert!(all.starts_with("<script>") && all.ends_with("<body>Map</body></html>") && !all.contains("moonship-app "), "{all}");
        assert!(all.contains(r#""structuredContent":{"places":["a","b"]}"#) && all.contains(r"\u003c/script>\u003cb>"), "{all}");
        assert_eq!(all.matches("</script>").count(), 1);
        // One whose page is gone, or leads elsewhere, is none.
        assert_eq!(whole(format!("{BEGINS}../a.app{ENDS}\n"), &held), None);
        std::fs::remove_file(folder.join(&page)).unwrap();
        assert_eq!(whole(words, &held), None);
        assert_eq!(whole("<p>1</p>".into(), &held).as_deref(), Some("<p>1</p>"));
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::remove_dir_all(apps::folder().unwrap()).unwrap();
    }

    #[test]
    fn a_page_is_given_no_part_of_a_result_that_it_does_not_know() {
        for (part, takes) in [
            (r#"{"type":"text","text":"a"}"#, true),
            (r#"{"type":"image","source":{"data":"a"}}"#, false),
            (r#"{"type":"image","data":"a","mimeType":"image/png"}"#, true),
            (r#"{"type":"resource","resource":{"uri":"ui://a","text":"b"}}"#, true),
            (r#"{"type":"moon"}"#, false),
        ] {
            assert_eq!(block(&J::parse(part).unwrap()).is_some(), takes, "{part}");
        }
    }

    /// What is too much for a page is shown as the step alone.
    #[test]
    fn a_result_of_very_much_makes_no_page() {
        let long = format!(r#"{{"content":[{{"type":"text","text":"{}"}}]}}"#, "a".repeat(MOST));
        assert_eq!(call(&long).words("x"), None);
    }
}
