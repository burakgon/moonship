//! Takes a project out of Moonship: its tabs close, its rows leave the list,
//! and what a person set on its page is forgotten. The first call tells what
//! goes, the second brings the key of that answer back and does all of it.
//! Nothing on the disk changes: its folder and those of its workspaces stay
//! where they are.
use super::settings::{self, Project, Rule};
use crate::json::{Kind, Value, quoted};
use crate::sys;
use std::os::unix::net::UnixStream;

/// Refused where something changed since the look that gave the key.
pub(crate) const CHANGED: &str = "This project changed. Look again at what would go.";
pub(super) const NOT_THERE: &str = "This project is not in Moonship. Refresh Projects.";

/// What goes with a project.
struct Plan {
    root: String,
    /// Its rows, its own folder's first: the id of each, and its Terminals
    /// as the Core tells them.
    rows: Vec<(String, String)>,
    /// What a person set for it, by the tabs of its page and in their order.
    settings: Vec<&'static str>,
    variables: usize,
    key: String,
}

impl Plan {
    fn of(core: &mut UnixStream, root: &str) -> Result<Self, String> {
        let mut rows = Vec::new();
        for (id, _) in rows_of(core, root)? {
            // Its folder and its name have a line each before them.
            let facts = super::exchange(core, false, &["deletion", &id])?;
            rows.push((id, facts.split('\n').nth(3).ok_or(super::UPDATE)?.to_owned()));
        }
        if rows.is_empty() {
            return Err(NOT_THERE.into());
        }
        // Settings that do not read stay as they are, for a person to look at.
        let kept = settings::load().projects.remove(root).unwrap_or_default();
        let settings = set(&kept);
        let mut seen = vec!["remove".to_owned(), root.to_owned()];
        seen.extend(rows.iter().flat_map(|(id, terminals)| [id.clone(), terminals.clone()]));
        seen.push(format!("{:?}", said(&kept)));
        let key = sys::sha256(seen.join("\0").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        Ok(Self { root: root.to_owned(), rows, settings, variables: kept.variables.len(), key })
    }

    /// How many tabs close, its Helpers' too.
    fn terminals(&self) -> impl Iterator<Item = &str> {
        self.rows.iter().flat_map(|(_, terminals)| terminals.split(',')).filter(|id| !id.is_empty())
    }

    fn json(&self) -> String {
        let list = |words: Vec<String>| words.join(",");
        let variables = if self.variables > 0 { format!(r#","variables":{}"#, self.variables) } else { String::new() };
        format!(
            r#"{{"version":1,"key":"{}","root":{},"workspaces":[{}],"terminals":[{}],"settings":[{}]{variables}}}"#,
            self.key,
            quoted(&self.root),
            list(self.rows.iter().map(|(id, _)| quoted(id)).collect()),
            list(self.terminals().map(str::to_owned).collect()),
            list(self.settings.iter().map(|tab| quoted(tab)).collect()),
        )
    }
}

/// The rows of a project, its own folder's first, each with how many
/// Terminals are open in it.
pub(super) fn rows_of(core: &mut UnixStream, root: &str) -> Result<Vec<(String, usize)>, String> {
    let listing = super::exchange(core, false, &["list"])?;
    let value = crate::json::parse(&listing).ok_or(super::UPDATE)?;
    let Some(Value { kind: Kind::Array(items), .. }) = value.get("workspaces") else { return Err(super::UPDATE.into()) };
    let text = |item: &Value, key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
    let mut rows = Vec::new();
    for item in items.iter().filter(|item| text(item, "root").as_deref() == Some(root)) {
        let open = match item.get("terminals") {
            Some(Value { kind: Kind::Array(terminals), .. }) => terminals.len(),
            _ => 0,
        };
        let own = text(item, "folder").as_deref() == Some(root);
        rows.extend(text(item, "id").map(|id| (!own, id, open)));
    }
    rows.sort_by_key(|(other, ..)| *other);
    Ok(rows.into_iter().map(|(_, id, open)| (id, open)).collect())
}

/// What a person said of a project themselves: not what Moonship notes to
/// find it again, which may change by itself.
fn said(project: &Project) -> Project {
    Project { first: String::new(), remote: String::new(), device: 0, inode: 0, tips: String::new(), formerly: vec![], ..project.clone() }
}

fn set(project: &Project) -> Vec<&'static str> {
    let of = [
        ("new-work", !project.workspaces.is_empty() || project.branch.is_some() || !project.start.is_empty()),
        ("copied", !project.shared.is_empty()),
        ("variables", !project.variables.is_empty() || project.without_ports),
        ("cleanup", project.cleanup != Rule::default()),
        ("name-and-mark", [&project.name, &project.color, &project.mark].iter().any(|word| !word.is_empty())),
    ];
    of.into_iter().filter_map(|(tab, set)| set.then_some(tab)).collect()
}

/// Forgets a project's settings: what they were, for them to be put back.
fn forget_settings(root: &str) -> Result<Option<Project>, String> {
    if !settings::load().projects.contains_key(root) {
        return Ok(None);
    }
    settings::update(|store| Ok(store.projects.remove(root)))
}

/// What goes with the project, and the key that does it.
pub(super) fn look(core: &mut UnixStream, root: &str) -> Result<String, String> {
    Plan::of(core, root).map(|plan| plan.json())
}

/// Does it, where nothing changed since the look that gave `key`.
pub(super) fn leave(core: &mut UnixStream, root: &str, key: &str) -> Result<String, String> {
    let plan = Plan::of(core, root)?;
    if plan.key != key {
        return Err(CHANGED.into());
    }
    let rows: Vec<&str> = plan.rows.iter().flat_map(|(id, terminals)| [id.as_str(), terminals]).collect();
    // From here on nothing opens in it, until it is gone or this connection
    // ends: all of its tabs close, or none.
    super::exchange(core, false, &[&["leaving"], &rows[..]].concat()).map_err(|why| if why == crate::review::workspaces::removal::CHANGED { CHANGED.to_owned() } else { why })?;
    let kept = forget_settings(root)?;
    let ids: Vec<&str> = plan.rows.iter().map(|(id, _)| id.as_str()).collect();
    if let Err(why) = super::exchange(core, false, &[&["deleted"], &ids[..]].concat()) {
        // Its rows are there still: so is what was said of it.
        if let Some(kept) = kept {
            let _ = settings::update(|store| {
                store.projects.insert(root.to_owned(), kept);
                Ok(())
            });
        }
        return Err(why);
    }
    Ok(format!(r#"{{"version":1,"removed":{},"closed":{}}}"#, ids.len(), plan.terminals().count()))
}

/// The same as a phone of before asks it, without a look: only once no tab
/// of the project is open.
pub(super) fn leave_unseen(core: &mut UnixStream, root: &str) -> Result<String, String> {
    let rows = rows_of(core, root)?;
    match rows.iter().map(|(_, open)| open).sum::<usize>() {
        0 => {}
        1 => return Err("Close the project’s Terminal first: 1 is open.".to_owned()),
        open => return Err(format!("Close the project’s Terminals first: {open} are open.")),
    }
    // Workspaces that share a folder first, then the folders' own.
    for (id, _) in rows.iter().rev() {
        super::exchange(core, false, &["forget", id])?;
    }
    forget_settings(root)?;
    Ok(format!(r#"{{"version":1,"removed":{}}}"#, rows.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::settings::How;

    /// Each tab of the page is named only for what a person said there, and
    /// what Moonship notes by itself neither is nor makes the look old.
    #[test]
    fn a_projects_settings_are_told_by_the_tabs_a_person_changed() {
        let noted = Project { first: "9f3c".into(), remote: "git@example.com:o/orbit".into(), inode: 7, formerly: vec!["old".into()], ..Project::default() };
        assert_eq!((set(&noted), said(&noted)), (vec![], Project::default()));
        let all = Project {
            mark: "O".into(),
            start: "develop".into(),
            shared: vec![("node_modules".into(), How::Link)],
            variables: vec![("API_URL".into(), "x".into())],
            cleanup: Rule { days: Some(3), ..Rule::default() },
            ..noted
        };
        assert_eq!(set(&all), ["new-work", "copied", "variables", "cleanup", "name-and-mark"]);
        assert_ne!(said(&all), said(&Project { start: "main".into(), ..all.clone() }));
        // The tick for its workspaces' ports stands among its variables.
        let portless = Project { without_ports: true, ..Project::default() };
        assert_eq!((set(&portless), said(&portless)), (vec!["variables"], portless));
    }
}
