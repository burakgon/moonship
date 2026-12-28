//! That an agent wrote down what it is to know from then on (0.52): an edit of
//! its rules or of its own notes, which would stand among the edits as any
//! other. The step says so, with the first line that is new.

use super::{J, Talk};
use crate::chat::show::sentence;

/// What such a step tells.
const MEMORY: &str = "memory";

/// Whether `path` is a file that `agent` reads as it begins, to know what is
/// written there: the rules of the project or of the person, and Claude's own
/// notes on a project.
fn known(agent: &str, path: &str) -> bool {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let within = |inner: &str| folder == inner || folder.ends_with(&format!("/{inner}")) || folder.starts_with(&format!("{inner}/")) || folder.contains(&format!("/{inner}/"));
    match agent {
        "claude" => {
            let mut above = folder.rsplit('/');
            let own = above.next() == Some("memory") && above.nth(1) == Some("projects");
            matches!(name, "CLAUDE.md" | "CLAUDE.local.md") || name.ends_with(".md") && (own || within(".claude/rules"))
        }
        "agy" => matches!(name, "GEMINI.md" | "AGENTS.md"),
        _ => matches!(name, "AGENTS.md" | "AGENTS.override.md"),
    }
}

/// The first line that is new, in words: what the head of a note says of it,
/// else the first of the text itself.
fn first_new(diff: &str) -> Option<String> {
    let added = || diff.lines().filter(|line| !line.starts_with("+++")).filter_map(|line| line.strip_prefix('+')).map(str::trim);
    let about = added().next() == Some("---");
    let about = about.then(|| added().skip(1).take_while(|line| *line != "---").find_map(|line| line.strip_prefix("description:"))).flatten();
    let about = about.map(|about| about.trim().trim_matches(['"', '\''])).filter(|about| !about.is_empty()).map(str::to_owned);
    // Behind its head, where it has one.
    let head = if added().next() == Some("---") { added().skip(1).position(|line| line == "---").map_or(0, |at| at + 2) } else { 0 };
    let text = || added().skip(head).map(sentence).find(|line| line.chars().any(char::is_alphanumeric));
    about.or_else(text)
}

impl Talk {
    /// A step as it is put: one that changed what its agent knows says so.
    pub(super) fn remembers(&self, mut item: J) -> J {
        let landed = item.str("kind") == Some("step") && item.str("verb") == Some("edit") && item.str("state") == Some("done");
        let agent = self.head.str("agent").unwrap_or_default();
        if landed && item.str("what").is_some_and(|path| known(agent, path)) {
            let line = item.str("diff").and_then(first_new);
            item.set(MEMORY, line.map_or_else(J::obj, |line| J::obj().with("line", line)));
        }
        item
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{request, talk};
    use super::*;

    #[test]
    fn what_an_agent_reads_as_it_begins_is_its_memory() {
        for path in ["CLAUDE.md", "web/CLAUDE.local.md", "~/.claude/CLAUDE.md", ".claude/rules/tests.md", "/orbit/.claude/rules/web/forms.md", "~/.claude/projects/-orbit/memory/MEMORY.md", "/x/projects/-orbit/memory/tests.md"] {
            assert!(known("claude", path), "{path}");
        }
        for path in ["AGENTS.md", "docs/memory/tests.md", "src/claude.md", ".claude/rules/run.sh", "projects/memory/x.md", ".claude/settings.json", "my.claude/rules/x.md"] {
            assert!(!known("claude", path), "{path}");
        }
        assert!(known("codex", "AGENTS.md") && known("pi", "/orbit/AGENTS.md") && known("agy", "GEMINI.md"));
        assert!(!known("codex", "CLAUDE.md") && !known("agy", "CLAUDE.md"));
    }

    #[test]
    fn the_first_line_that_is_new_says_what_it_remembers() {
        assert_eq!(first_new("--- a/CLAUDE.md\n+++ b/CLAUDE.md\n@@ -1,2 +1,4 @@\n # Orbit\n-Old.\n+\n+- **Release notes** are written in English. Always.\n+- More.\n").as_deref(), Some("Release notes are written in English."));
        assert_eq!(first_new("@@ -0,0 +1,6 @@\n+---\n+name: tests\n+description: \"The tests run on Linux\"\n+---\n+\n+They take ten minutes.\n").as_deref(), Some("The tests run on Linux"));
        assert_eq!(first_new("@@ -0,0 +1,5 @@\n+---\n+name: tests\n+---\n+\n+They take ten minutes.\n").as_deref(), Some("They take ten minutes."));
        // A line of the list of notes leads to one.
        assert_eq!(first_new("@@ -3 +3,2 @@\n one\n+- [Tests](tests.md) — on Linux alone\n").as_deref(), Some("Tests — on Linux alone"));
        assert_eq!((first_new("@@ -1,2 +1 @@\n a\n-b\n"), first_new("+\n+---\n"), first_new("")), (None, None, None));
    }

    #[test]
    fn a_step_that_changed_what_its_agent_knows_says_so_once_it_landed() {
        let mut t = talk("remembers");
        t.head = J::obj().with("agent", "claude");
        let edit = |id: &str, what: &str, state: &str| request(&format!(r#"{{"id":"{id}","kind":"step","verb":"edit","title":"Edited","what":"{what}","state":"{state}","add":1,"del":0,"diff":"@@ -1 +1,2 @@\n a\n+Use tabs.\n"}}"#));
        t.put(edit("s1", "CLAUDE.md", "doing"));
        assert_eq!(t.item("s1").unwrap().get(MEMORY), None);
        t.put(edit("s1", "CLAUDE.md", "done"));
        assert_eq!(t.item("s1").unwrap().get(MEMORY).unwrap().text(), r#"{"line":"Use tabs."}"#);
        // Without its lines, as one of long ago, it says that alone.
        let mut old = edit("s2", "CLAUDE.md", "done");
        old.remove("diff");
        t.put(old);
        assert_eq!(t.item("s2").unwrap().get(MEMORY).unwrap().text(), "{}");
        for (id, what, state) in [("s3", "src/a.rs", "done"), ("s4", "CLAUDE.md", "failed"), ("s5", "CLAUDE.md", "refused")] {
            t.put(edit(id, what, state));
            assert_eq!(t.item(id).unwrap().get(MEMORY), None, "{id}");
        }
    }
}
