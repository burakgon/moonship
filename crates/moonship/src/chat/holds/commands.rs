//! The commands and skills an agent has: the line each says of itself, what
//! goes after it, and since 0.51 whose it is and the file that says what it
//! does, for two of one name look alike without.

use super::{FILES, Homes, LOOKED_AT, field, front, outside, read, repository, walk};
use crate::chat::js::J;
use std::path::{Path, PathBuf};

/// How much one says of itself at most, in letters: a client shows less even
/// of the one that is lit.
const ABOUT: usize = 1000;

/// What one says of itself, as long as a client has use for it.
pub fn said(about: &str) -> String {
    let about = about.trim();
    if about.chars().count() <= ABOUT { about.to_owned() } else { format!("{}…", about.chars().take(ABOUT - 1).collect::<String>().trim_end()) }
}

/// One of those that Claude Code told as it began, as `initialize` has it
/// (2.1.358): a skill of the person's or the project's says so behind its
/// words, one that a plugin brings before them. None for one that no person
/// has a use for.
pub fn of_claude(told: &J) -> Option<J> {
    let name = told.str("name").filter(|name| !name.starts_with("__"))?;
    let about = told.str("description").unwrap_or_default();
    if about.starts_with("(removed)") {
        return None;
    }
    let ending = told.str("descriptionEnding").unwrap_or_default();
    let mut about = about.strip_suffix(ending).unwrap_or(about);
    let mut from = match told.str("source") {
        Some("project") => Some("project".to_owned()),
        Some("user") => Some("you".to_owned()),
        _ => told.flag("builtin").then(|| "agent".to_owned()),
    };
    if from.is_none()
        && let Some((plugin, _)) = name.split_once(':')
        && let Some(rest) = about.strip_prefix(&format!("({plugin}) "))
    {
        (about, from) = (rest, Some(format!("plugin {plugin}")));
    }
    let mut one = J::obj().with("name", format!("/{name}")).with("about", said(about)).with("hint", told.str("argumentHint").unwrap_or_default());
    // What its own menu says of it, in few words.
    for (part, value) in [("short", told.str("menuDescription").filter(|short| !short.is_empty()).map(str::to_owned)), ("from", from)] {
        if let Some(value) = value {
            one.set(part, value);
        }
    }
    Some(one)
}

/// One of Pi's, with where it found it.
pub fn of_pi(told: &J) -> J {
    let mut one = J::obj().with("name", format!("/{}", told.str("name").unwrap_or_default())).with("about", said(told.str("description").unwrap_or_default())).with("hint", "");
    let Some(place) = told.get("sourceInfo") else { return one };
    let from = match (place.str("origin"), place.str("scope")) {
        (Some("package"), _) => place.str("baseDir").and_then(|dir| Path::new(dir).file_name()?.to_str()).map(|name| format!("plugin {name}")),
        (_, Some("project")) => Some("project".into()),
        (_, Some("user")) => Some("you".into()),
        _ => None,
    };
    for (part, value) in [("from", from), ("path", place.str("path").filter(|path| path.starts_with('/')).map(str::to_owned))] {
        if let Some(value) = value {
            one.set(part, value);
        }
    }
    one
}

/// What the agent told, each with the file it has, and what its files give
/// beside that.
pub fn joined(mut told: Vec<J>, files: Vec<J>) -> Vec<J> {
    for file in files {
        match told.iter_mut().find(|one| one.str("name") == file.str("name")) {
            Some(one) if one.str("from").is_none_or(|from| file.str("from") == Some(from)) => {
                for part in ["from", "path"] {
                    if let Some(value) = file.get(part) {
                        one.set(part, value.clone());
                    }
                }
            }
            Some(_) => {}
            None => told.push(file),
        }
    }
    told
}

/// All of an agent's, each said to be somebody's: of one that says nothing
/// itself and has no file, what an MCP server brings, no more is known than
/// that the agent has it. A client tells whose they are of all or of none.
pub fn whose(mut all: Vec<J>) -> Vec<J> {
    for one in all.iter_mut().filter(|one| one.get("from").is_none()) {
        one.set("from", "agent");
    }
    all
}

/// The commands and skills Claude Code is given for `folder` by files: the
/// project's and the person's `commands` (a folder within names it
/// `folder:name`) and `skills`, and those that the plugins bring that are on
/// there, `plugin:name`, as `[{name,about,hint,from,path}]`. A skill whose
/// folder has another name goes by that, `also`.
pub fn commands(agent: &str, folder: &str, homes: &Homes) -> Vec<J> {
    if agent != "claude" {
        return Vec::new();
    }
    let folder = Path::new(folder);
    let mut places = vec![folder.join(".claude")];
    if let Some(top) = repository(folder).filter(|top| top != folder) {
        places.push(top.join(".claude"));
    }
    // The home folder's own are the person's, also where it is a project.
    places.retain(|place| homes.claude.as_ref() != Some(place));
    let mut rows = Vec::new();
    let mut looks = LOOKED_AT;
    for place in &places {
        // Elsewhere what stands in it is looked at, and no more.
        let deep = if outside(&place.join("commands"), folder).is_none() { 3 } else { 0 };
        given(place, "", "project", deep, &mut looks, &mut rows);
    }
    looks = LOOKED_AT;
    if let Some(own) = &homes.claude {
        given(own, "", "you", 3, &mut looks, &mut rows);
    }
    looks = LOOKED_AT;
    for (plugin, dir) in super::plugins(folder, homes) {
        given(&dir, &format!("{plugin}:"), &format!("plugin {plugin}"), 3, &mut looks, &mut rows);
    }
    rows
}

/// Adds those of `place`, whose names begin with `before`, to `rows`: its
/// `commands`, `deep` folders down, and its `skills`, no more than `most`
/// entries looked at.
fn given(place: &Path, before: &str, from: &str, deep: usize, most: &mut usize, rows: &mut Vec<J>) {
    let mut add = |name: &str, also: Option<&str>, path: &Path, text: &str| {
        let name = format!("/{before}{name}");
        if rows.len() >= FILES || rows.iter().any(|row| row.str("name") == Some(&name)) {
            return;
        }
        let (fields, body) = front(text);
        let about = field(&fields, "description").or_else(|| body.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with('#'))).unwrap_or_default();
        let row = J::obj().with("name", name).with("about", said(about)).with("hint", field(&fields, "argument-hint").unwrap_or_default()).with("from", from).with("path", path.display().to_string());
        rows.push(match also {
            Some(also) => row.with("also", format!("/{before}{also}")),
            None => row,
        });
    };
    let commands = place.join("commands");
    let mut found = Vec::new();
    walk(&commands, deep, most, &mut found);
    found.sort();
    for path in found {
        let Ok(rest) = path.strip_prefix(&commands) else { continue };
        let name = rest.with_extension("").components().filter_map(|c| c.as_os_str().to_str()).collect::<Vec<_>>().join(":");
        if let Some(text) = read(&path) {
            add(&name, None, &path, &text);
        }
    }
    let Ok(skills) = std::fs::read_dir(place.join("skills")) else { return };
    let mut skills: Vec<PathBuf> = skills.flatten().take(*most).map(|e| e.path().join("SKILL.md")).filter(|p| p.is_file()).collect();
    skills.sort();
    skills.truncate(FILES);
    for path in skills {
        let Some(text) = read(&path) else { continue };
        let (fields, _) = front(&text);
        let of_folder = path.parent().and_then(|dir| dir.file_name()?.to_str()).unwrap_or_default();
        let name = field(&fields, "name").unwrap_or(of_folder);
        if !name.is_empty() {
            add(name, (name != of_folder).then_some(of_folder), &path, &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::lab;
    use super::*;

    #[test]
    fn what_goes_after_a_command_is_told_as_its_file_says_it() {
        let base = lab("hints");
        let commands_in = base.join(".claude/commands");
        std::fs::create_dir_all(&commands_in).unwrap();
        for (name, hint) in [("fix", "[issue-number]"), ("review", "[pr-number] [priority]"), ("say", "one of 'a' or 'b'"), ("tag", "add [name] | remove [name]"), ("test", "\"[pattern]\"")] {
            std::fs::write(commands_in.join(name).with_extension("md"), format!("---\ndescription: One\nargument-hint: {hint}\n---\nDo it.\n")).unwrap();
        }
        let homes = Homes { claude: None, codex: None, managed: base.join("none") };
        let told: Vec<(String, String)> = commands("claude", &base.display().to_string(), &homes).iter().map(|c| (c.str("name").unwrap().to_owned(), c.str("hint").unwrap().to_owned())).collect();
        let told: Vec<(&str, &str)> = told.iter().map(|(name, hint)| (name.as_str(), hint.as_str())).collect();
        assert_eq!(told, [("/fix", "[issue-number]"), ("/review", "[pr-number] [priority]"), ("/say", "one of 'a' or 'b'"), ("/tag", "add [name] | remove [name]"), ("/test", "[pattern]")]);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// Claude Code 2.1.357 runs a skill by either.
    #[test]
    fn a_skill_goes_by_its_own_name_and_by_its_folders() {
        let base = lab("skill-names");
        for (folder, says) in [("resume", "name: cv-writer\n"), ("same", "name: same\n"), ("unnamed", "")] {
            std::fs::create_dir_all(base.join("own/skills").join(folder)).unwrap();
            std::fs::write(base.join("own/skills").join(folder).join("SKILL.md"), format!("---\n{says}description: One\n---\nDo it.\n")).unwrap();
        }
        let homes = Homes { claude: Some(base.join("own")), codex: None, managed: base.join("none") };
        let names: Vec<String> = commands("claude", &base.display().to_string(), &homes).iter().map(|c| format!("{} {}", c.str("name").unwrap(), c.str("also").unwrap_or("-"))).collect();
        assert_eq!(names, ["/cv-writer /resume", "/same -", "/unnamed -"]);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// As the types of sub-agents: a repository brings what it wants, a link
    /// to anywhere, too.
    #[test]
    fn a_projects_commands_are_looked_for_within_a_bound_and_no_further_through_a_link_out_of_it() {
        let base = lab("commands-out");
        let write = |path: &str| {
            let path = base.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "---\ndescription: One\n---\nDo it.\n").unwrap();
        };
        let homes = Homes { claude: Some(base.join("own")), codex: None, managed: base.join("none") };
        let names = || commands("claude", &base.join("project").display().to_string(), &homes).iter().filter_map(|c| c.str("name").map(str::to_owned)).collect::<Vec<_>>();
        write("shared/top.md");
        write("shared/private/plans.md");
        std::os::unix::fs::symlink("../../shared", base.join("project/.claude/commands")).unwrap();
        assert_eq!(names(), ["/top"]);
        // The person's own may be a link to wherever they keep them.
        std::os::unix::fs::symlink("../shared", base.join("own/commands")).unwrap();
        assert_eq!(names(), ["/top", "/private:plans"]);
        std::fs::remove_file(base.join("own/commands")).unwrap();
        // One bound for all of the project's.
        std::fs::remove_file(base.join("project/.claude/commands")).unwrap();
        for n in 0..30 {
            write(&format!("project/.claude/commands/{n}/one.md"));
            for other in 0..100 {
                std::fs::write(base.join(format!("project/.claude/commands/{n}/{other}.txt")), "").unwrap();
            }
        }
        let found = names().len();
        assert!((1..30).contains(&found), "{found}");
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// Whose each is, and where it is read: as Claude Code 2.1.358 told them
    /// in the real lab, and as its files have them.
    #[test]
    fn a_command_says_whose_it_is_and_has_its_file_and_all_that_it_says_of_itself() {
        let base = lab("whose");
        let write = |path: &str, text: &str| {
            let path = base.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let long = "Reads the changes of a branch and says what is wrong with them. ".repeat(8);
        write("project/.claude/skills/release/SKILL.md", &format!("---\nname: release\ndescription: {long}\n---\n# Release\n"));
        write("own/commands/tidy/up.md", "Tidy it up\n");
        write("plug/skills/chart/SKILL.md", "---\nname: chart\ndescription: Draws a chart\n---\n");
        write("plug/commands/look.md", "---\ndescription: Look at it\n---\nLook\n");
        write("own/plugins/installed_plugins.json", &format!(r#"{{"version":2,"plugins":{{"orbit-tools@market":[{{"scope":"user","installPath":{}}}],"off@market":[{{"installPath":"/none"}}]}}}}"#, J::from(base.join("plug").display().to_string()).text()));
        write("own/settings.json", r#"{"enabledPlugins":{"orbit-tools@market":true}}"#);
        let homes = Homes { claude: Some(base.join("own")), codex: None, managed: base.join("none") };
        let files = commands("claude", &base.join("project").display().to_string(), &homes);
        let short = |row: &J| {
            let path = row.str("path").map(|path| path.strip_prefix(&format!("{}/", base.display())).unwrap().to_owned());
            (row.str("name").unwrap().to_owned(), row.str("from").unwrap_or("-").to_owned(), path.unwrap_or("-".into()))
        };
        let whose = |name: &str, from: &str, path: &str| (name.to_owned(), from.to_owned(), path.to_owned());
        assert_eq!(files.iter().map(short).collect::<Vec<_>>(), [
            whose("/release", "project", "project/.claude/skills/release/SKILL.md"),
            whose("/tidy:up", "you", "own/commands/tidy/up.md"),
            whose("/orbit-tools:look", "plugin orbit-tools", "plug/commands/look.md"),
            whose("/orbit-tools:chart", "plugin orbit-tools", "plug/skills/chart/SKILL.md"),
        ]);
        assert_eq!(files[0].str("about"), Some(long.trim()));
        let told = [
            format!(r#"{{"name":"release","description":"{long}(project)","argumentHint":"","source":"project","descriptionEnding":"(project)"}}"#),
            r#"{"name":"orbit-tools:chart","description":"(orbit-tools) Draws a chart","argumentHint":"","aliases":["chart"]}"#.into(),
            r#"{"name":"tidy:up","description":"Tidy what was compacted","argumentHint":"","builtin":true,"menuDescription":"Tidy"}"#.into(),
            r#"{"name":"agents","description":"(removed) Ask Claude to create subagents","argumentHint":"","builtin":true}"#.into(),
            r#"{"name":"__remote-workflow","description":"Run the workflow script","argumentHint":"","builtin":true}"#.into(),
            r#"{"name":"mcp__tracker__triage","description":"Sort what is open","argumentHint":""}"#.into(),
        ];
        let told: Vec<J> = told.iter().filter_map(|line| of_claude(&J::parse(line).unwrap())).collect();
        assert_eq!((told[0].str("about"), told[1].str("about"), told[2].str("short")), (Some(long.trim()), Some("Draws a chart"), Some("Tidy")));
        // One of the agent's own is not said to be a file's of that name,
        // and one that an MCP server brings is said to be somebody's too.
        assert_eq!(super::whose(joined(told, files)).iter().map(short).collect::<Vec<_>>(), [
            whose("/release", "project", "project/.claude/skills/release/SKILL.md"),
            whose("/orbit-tools:chart", "plugin orbit-tools", "plug/skills/chart/SKILL.md"),
            whose("/tidy:up", "agent", "-"),
            whose("/mcp__tracker__triage", "agent", "-"),
            whose("/orbit-tools:look", "plugin orbit-tools", "plug/commands/look.md"),
        ]);
        let pi = |place: &str| of_pi(&J::parse(&format!(r#"{{"name":"fix-tests","description":"Fix failing tests","source":"prompt","sourceInfo":{place}}}"#)).unwrap());
        let of = |one: &J| (one.str("from").map(str::to_owned), one.str("path").map(str::to_owned));
        assert_eq!(of(&pi(r#"{"path":"/w/.pi/prompts/fix-tests.md","source":"local","scope":"project","origin":"top-level"}"#)), (Some("project".into()), Some("/w/.pi/prompts/fix-tests.md".into())));
        assert_eq!(of(&pi(r#"{"path":"/p/orbit-pack/fix.md","source":"npm","scope":"user","origin":"package","baseDir":"/p/orbit-pack"}"#)).0, Some("plugin orbit-pack".into()));
        assert_eq!(of(&of_pi(&J::parse(r#"{"name":"old"}"#).unwrap())), (None, None));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
