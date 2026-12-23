//! The types of sub-agents an agent may hand work to in a folder, read from
//! the files it keeps them in: where each agent looks, how a file of its
//! says what it is, and how a new one begins, as the agent's own pages tell
//! it. What an agent has built in is listed for Claude Code alone, whose
//! program tells it.

use super::{FILES, about, field, front, homely, leads_out, plain, read, repository, shown};
use crate::agents::Agent;
use crate::chat::js::J;
use std::path::{Path, PathBuf};

/// Where in a project an agent looks for its folder of them.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Looks {
    /// In the folder it works in alone.
    Here,
    /// At the top of the repository; in its folder where there is none.
    Top,
    /// In its folder and in each above it up to the top of the repository.
    Up,
}

/// How deep in that folder.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Within {
    Files,
    /// In folders within it, too.
    Folders,
    /// Or in a folder of its own, by this name.
    Named(&'static str),
}

/// What a file without a name of its own is called by.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Called {
    File,
    /// The way to it from the folder: `team/reviewer`.
    Way,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Says {
    /// Front matter, then what it is.
    Markdown,
    Toml,
}

/// The person's own folder of them: in the folder a variable of the agent's
/// names, else in one of the home folder's, where it has one there.
type Own = (&'static str, Option<&'static str>, &'static str);

struct Kept {
    agent: &'static str,
    /// In a project; a new one goes into the first.
    project: &'static [&'static str],
    looks: Looks,
    own: &'static [Own],
    within: Within,
    says: Says,
    called: Called,
    /// What the agent takes no file without.
    needs: &'static [&'static str],
    /// What a new one says beside its name and what it is for, as lines of
    /// its own; none where Moonship makes none, as the agent's pages do not
    /// agree on where it goes.
    new: Option<&'static str>,
}

const KEPT: [Kept; 9] = [
    Kept {
        agent: "claude",
        project: &[".claude/agents"],
        looks: Looks::Up,
        own: &[("CLAUDE_CONFIG_DIR", Some(".claude"), "agents")],
        within: Within::Files,
        says: Says::Markdown,
        called: Called::File,
        needs: &[],
        new: Some("tools: Read, Grep, Glob, Bash\n"),
    },
    Kept {
        agent: "codex",
        project: &[".codex/agents"],
        looks: Looks::Up,
        own: &[("CODEX_HOME", Some(".codex"), "agents")],
        within: Within::Folders,
        says: Says::Toml,
        called: Called::File,
        needs: &["name", "description", "developer_instructions"],
        new: Some(""),
    },
    Kept {
        agent: "opencode",
        project: &[".opencode/agents"],
        looks: Looks::Up,
        own: &[("OPENCODE_CONFIG_DIR", None, "agents"), ("XDG_CONFIG_HOME", Some(".config"), "opencode/agents")],
        within: Within::Folders,
        says: Says::Markdown,
        called: Called::Way,
        needs: &[],
        new: Some("mode: subagent\n"),
    },
    Kept {
        agent: "gemini",
        project: &[".gemini/agents"],
        looks: Looks::Here,
        own: &[("GEMINI_CLI_HOME", Some(""), ".gemini/agents")],
        within: Within::Files,
        says: Says::Markdown,
        called: Called::File,
        needs: &["name", "description"],
        new: Some("tools:\n  - read_file\n  - grep_search\n  - glob\n"),
    },
    Kept {
        agent: "qwen",
        project: &[".qwen/agents"],
        looks: Looks::Here,
        own: &[("QWEN_HOME", Some(".qwen"), "agents")],
        within: Within::Files,
        says: Says::Markdown,
        called: Called::File,
        needs: &["name", "description"],
        new: Some("tools:\n  - read_file\n  - grep_search\n  - glob\n"),
    },
    Kept {
        agent: "kimi",
        project: &[".kimi-code/agents", ".agents/agents"],
        looks: Looks::Top,
        own: &[("KIMI_CODE_HOME", Some(".kimi-code"), "agents"), ("HOME", None, ".agents/agents")],
        within: Within::Folders,
        says: Says::Markdown,
        called: Called::File,
        needs: &["description"],
        new: Some("tools: Read, Grep, Glob, Bash\n"),
    },
    Kept {
        agent: "droid",
        project: &[".factory/droids"],
        looks: Looks::Top,
        own: &[("HOME", None, ".factory/droids")],
        within: Within::Files,
        says: Says::Markdown,
        called: Called::File,
        needs: &["name"],
        new: Some("tools: [\"Read\", \"Grep\", \"Glob\"]\n"),
    },
    Kept {
        agent: "auggie",
        project: &[".augment/agents"],
        looks: Looks::Top,
        own: &[("HOME", None, ".augment/agents")],
        within: Within::Files,
        says: Says::Markdown,
        called: Called::File,
        needs: &[],
        new: Some("tools: read, grep, find, ls\n"),
    },
    Kept {
        agent: "antigravity",
        project: &[".agents/agents"],
        looks: Looks::Up,
        own: &[("HOME", None, ".gemini/config/agents")],
        within: Within::Named("agent.md"),
        says: Says::Markdown,
        called: Called::File,
        needs: &["name", "description"],
        new: None,
    },
];

/// How many entries of its folders are looked at, a project's in all and the
/// person's own in all.
const LOOKED_AT: usize = 10 * FILES;

/// Where a variable of the environment an agent's program starts in leads.
pub type Leads<'a> = &'a dyn Fn(&str) -> Option<PathBuf>;

fn kept(agent: &str) -> Option<&'static Kept> {
    KEPT.iter().find(|kept| kept.agent == agent)
}

fn known(agent: &str) -> Option<Agent> {
    crate::agents::OFFERED.into_iter().find(|known| known.chat_name() == agent)
}

/// Whether Moonship knows where `agent`, by its name as a chat, keeps its
/// types of sub-agents.
pub fn has(agent: &str) -> bool {
    kept(agent).is_some()
}

/// The folders of a project where `kept`'s agent looks, working in `folder`:
/// the nearest first.
fn folders(kept: &Kept, folder: &Path) -> Vec<PathBuf> {
    let top = repository(folder).unwrap_or_else(|| folder.to_owned());
    let places: Vec<&Path> = match kept.looks {
        Looks::Here => vec![folder],
        Looks::Top => vec![&top],
        Looks::Up => folder.ancestors().take_while(|dir| dir.starts_with(&top)).collect(),
    };
    places.into_iter().flat_map(|place| kept.project.iter().map(|name| place.join(name))).collect()
}

/// The person's own folders of them.
fn own(kept: &Kept, leads: Leads<'_>) -> Vec<PathBuf> {
    let found = |(variable, home, rest): &Own| Some(leads(variable).or_else(|| Some(leads("HOME")?.join((*home)?)))?.join(rest));
    kept.own.iter().filter_map(found).collect()
}

/// Where `dir` of the project of `folder` really is, there or to be, where
/// that is not in the project: what a repository brings may be a link to
/// anywhere.
fn outside(dir: &Path, folder: &Path) -> Option<PathBuf> {
    let top = std::fs::canonicalize(repository(folder).as_deref().unwrap_or(folder)).ok()?;
    let real = dir.ancestors().find_map(|dir| std::fs::canonicalize(dir).ok())?;
    (!real.starts_with(top)).then_some(real)
}

/// Why none is made in `dir` of the project of `folder`, if none is.
fn not_made(dir: &Path, folder: &Path, own: &[PathBuf]) -> Option<String> {
    let real = outside(dir, folder).filter(|_| !own.iter().any(|own| own == dir))?;
    Some(format!("No new sub-agent is made here: {} leads out of this project, to {}.", shown(dir, folder), homely(&real)))
}

/// The files in `dir` that `kept`'s agent may take for one, by their names,
/// as far as `most` entries go; `deep` folders down.
fn files(kept: &Kept, dir: &Path, deep: usize, most: &mut usize) -> Vec<PathBuf> {
    let ends = if kept.says == Says::Toml { "toml" } else { "md" };
    let (mut found, mut left) = (Vec::new(), vec![(dir.to_owned(), deep)]);
    while let Some((dir, deep)) = left.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten().take(*most) {
            *most -= 1;
            let path = entry.path();
            // A link to a folder is not gone into: it might lead back.
            let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            match kept.within {
                _ if path.extension().is_some_and(|e| e == ends) => found.push(path),
                Within::Named(name) if folder => found.push(path.join(name)),
                Within::Folders if folder && deep > 0 => left.push((path, deep - 1)),
                _ => {}
            }
        }
    }
    // `new-agent` before `new-agent-2`.
    found.sort_by_key(|path| path.with_extension(""));
    found.truncate(FILES);
    found
}

/// Whether the agent leaves the file out by itself, or hands it no work.
fn left_out(kept: &Kept, path: &Path, fields: &[(String, String)]) -> bool {
    let says = |name: &str, value: &str| field(fields, name).is_some_and(|said| said.eq_ignore_ascii_case(value));
    kept.needs.iter().any(|name| field(fields, name).is_none())
        || match kept.agent {
            "opencode" => says("mode", "primary") || ["hidden", "disabled", "disable"].iter().any(|name| says(name, "true")),
            "gemini" => path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('_')),
            "auggie" => says("enabled", "false"),
            "antigravity" => says("subagent", "false"),
            _ => false,
        }
}

/// The sub-agents `agent` is given for `folder`: the project's, then the
/// person's, each by its name with what it is for, its model and file.
/// `told` is what its program said itself: those built in and of plugins
/// (`agents`), added where no file has the name, and that it does not say
/// which of them work now (`untold`).
pub fn list(agent: &str, folder: &str, leads: Leads<'_>, told: &J) -> Result<J, String> {
    let kept = kept(agent).ok_or(UNKNOWN)?;
    let folder = Path::new(folder);
    let own = own(kept, leads);
    // The home folder's own are the person's, also where it is a project.
    let project: Vec<PathBuf> = folders(kept, folder).into_iter().filter(|dir| !own.contains(dir)).collect();
    let mut rows: Vec<J> = Vec::new();
    let (mut of_project, mut of_own) = (LOOKED_AT, LOOKED_AT);
    let places = project.iter().map(|dir| (dir, "project")).chain(own.iter().map(|dir| (dir, "user")));
    for (dir, kind) in places {
        let ours = kind == "user";
        // Elsewhere what stands in it is looked at, and no more.
        let deep = if ours || outside(dir, folder).is_none() { 4 } else { 0 };
        for path in files(kept, dir, deep, if ours { &mut of_own } else { &mut of_project }) {
            let Some(text) = read(&path) else { continue };
            let (fields, body) = if kept.says == Says::Toml { (toml(&text), "") } else { front(&text) };
            if left_out(kept, &path, &fields) {
                continue;
            }
            let called = match kept.called {
                Called::File => path.file_stem().map(PathBuf::from),
                Called::Way => path.strip_prefix(dir).ok().map(|way| way.with_extension("")),
            };
            let name = field(&fields, "name").map(str::to_owned).or_else(|| called?.to_str().map(str::to_owned)).unwrap_or_default();
            if name.is_empty() || rows.iter().any(|r| r.str("name") == Some(&name)) {
                continue;
            }
            let mut row = J::obj().with("name", name).with("about", about(&fields, body)).with("kind", kind).with("path", path.display().to_string()).with("shown", shown(&path, folder));
            let tools = field(&fields, "tools").map(unbracketed);
            for (what, said) in [("model", field(&fields, "model")), ("tools", tools.as_deref())] {
                if let Some(said) = said.filter(|said| !said.is_empty()) {
                    row.set(what, said);
                }
            }
            if let Some(to) = leads_out(&path) {
                row.set("link", to);
            }
            rows.push(row);
        }
    }
    for listed in told.arr("agents") {
        let Some(name) = listed.str("name").filter(|n| !n.is_empty()) else { continue };
        if rows.iter().any(|r| r.str("name") == Some(name)) {
            continue;
        }
        let mut row = J::obj().with("name", name).with("about", listed.str("description").unwrap_or_default().chars().take(200).collect::<String>()).with("kind", "built-in");
        if let Some(model) = listed.str("model") {
            row.set("model", model);
        }
        rows.push(row);
    }
    let new = new_in(kept, folder);
    let mut answer = J::obj().with("agents", J::Arr(rows)).with("folder", new.display().to_string());
    if told.flag("untold") {
        answer.set("untold", true);
    }
    let why = kept.new.and_then(|_| not_made(&new, folder, &own));
    if kept.new.is_none() || why.is_some() {
        answer.set("new", false);
    }
    if let Some(why) = why {
        answer.set("why", why);
    }
    Ok(answer)
}

/// What a file lists in brackets, `["Read", Grep]`, on one line as what it
/// lists below a name.
fn unbracketed(value: &str) -> String {
    match value.strip_prefix('[').and_then(|list| list.strip_suffix(']')) {
        Some(list) => list.split(',').map(plain).filter(|one| !one.is_empty()).collect::<Vec<_>>().join(", "),
        None => value.to_owned(),
    }
}

const UNKNOWN: &str = "This agent defines no sub-agents Moonship knows.";

/// Where a new one goes: into the project, where the agent looks.
fn new_in(kept: &Kept, folder: &Path) -> PathBuf {
    folders(kept, folder).into_iter().next().unwrap_or_else(|| folder.to_owned())
}

/// Makes a new sub-agent's file in the project, from a beginning a person
/// fills in, under a name no other file has: its path.
pub fn make(agent: &str, folder: &str, leads: Leads<'_>) -> Result<J, String> {
    let kept = kept(agent).ok_or(UNKNOWN)?;
    let title = known(agent).map_or("The agent", Agent::title);
    let more = kept.new.ok_or_else(|| format!("{title}’s sub-agents are not made from here."))?;
    let dir = new_in(kept, Path::new(folder));
    if let Some(why) = not_made(&dir, Path::new(folder), &own(kept, leads)) {
        return Err(why);
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make {}: {e}", dir.display()))?;
    let ends = if kept.says == Says::Toml { "toml" } else { "md" };
    let (name, path) = (1..100)
        .map(|n| if n == 1 { "new-agent".to_owned() } else { format!("new-agent-{n}") })
        .map(|name| {
            let path = dir.join(format!("{name}.{ends}"));
            (name, path)
        })
        .find(|(_, path)| !path.exists())
        .ok_or("There are too many new sub-agents already.")?;
    let when = format!("When {title} should hand work to this agent, in one line.");
    let what = "What this agent is, what it does and how it answers.";
    let text = match (kept.says, kept.called) {
        (Says::Toml, _) => format!("name = \"{name}\"\ndescription = \"{when}\"\n{more}developer_instructions = \"\"\"\n{what}\n\"\"\"\n"),
        // The way to its file is its name.
        (Says::Markdown, Called::Way) => format!("---\ndescription: {when}\n{more}---\n\n{what}\n"),
        (Says::Markdown, Called::File) => format!("---\nname: {name}\ndescription: {when}\n{more}---\n\n{what}\n"),
    };
    // Never over a file: made only where none is.
    use std::io::Write as _;
    let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| format!("Could not make {}: {e}", path.display()))?;
    out.write_all(text.as_bytes()).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(J::obj().with("path", path.display().to_string()).with("name", name))
}

/// The strings a TOML file says before its first table, each on one line:
/// `name = "value"`, in the four ways TOML writes one.
fn toml(text: &str) -> Vec<(String, String)> {
    let (mut found, mut rest) = (Vec::new(), text.trim_start_matches('\u{feff}'));
    loop {
        rest = rest.trim_start();
        if rest.is_empty() || rest.starts_with('[') {
            return found;
        }
        let line = rest.split('\n').next().unwrap_or_default();
        let after = rest.get(line.len()..).unwrap_or_default();
        let Some((name, _)) = line.split_once('=').filter(|_| !line.starts_with('#')) else {
            rest = after;
            continue;
        };
        let value = rest.get(name.len() + 1..).unwrap_or_default().trim_start_matches([' ', '\t']);
        let Some((said, left)) = quoted(value) else {
            rest = after;
            continue;
        };
        found.push((name.trim().trim_matches(['"', '\'']).to_owned(), said.split_whitespace().collect::<Vec<_>>().join(" ")));
        // What stands after it on its line is a comment.
        rest = left.find('\n').and_then(|end| left.get(end..)).unwrap_or_default();
    }
}

/// The string of TOML that `text` begins with, and what follows it.
fn quoted(text: &str) -> Option<(String, &str)> {
    for quote in ["'''", "'"] {
        if let Some(inside) = text.strip_prefix(quote) {
            return inside.split_once(quote).filter(|(said, _)| quote.len() == 3 || !said.contains('\n')).map(|(said, left)| (said.to_owned(), left));
        }
    }
    let quote = if text.starts_with("\"\"\"") { "\"\"\"" } else { "\"" };
    let inside = text.strip_prefix(quote)?;
    let (mut said, mut chars) = (String::new(), inside.char_indices());
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => match chars.next()?.1 {
                // A line that goes on below, and the breaks: words apart.
                '\n' | '\r' | 'n' | 'r' | 't' => said.push(' '),
                wide @ ('u' | 'U') => {
                    let count = if wide == 'u' { 4 } else { 8 };
                    let digits: String = chars.by_ref().take(count).map(|(_, c)| c).collect();
                    said.push(u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32)?);
                }
                other => said.push(other),
            },
            '"' if inside[at..].starts_with(quote) => return Some((said, &inside[at + quote.len()..])),
            '\n' if quote.len() == 1 => return None,
            c => said.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests;
