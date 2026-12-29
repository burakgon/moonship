//! The projects of another computer as this one keeps them, for new work
//! while that one does not answer: which there are, of which repository each
//! is, and who can work in them. They are written as a listing tells them, so
//! that one reader does for both. What goes on in them is not in it, nor a
//! word that was said, nor what a profile starts its agent with.
use super::*;
use crate::{app::new_tab::Profile, json::quoted};
use std::fmt::Write as _;

impl Projects {
    /// The projects of a computer that told them, each by the row of its own
    /// folder, in one line; with its agents, so that a page there names who
    /// starts as it did.
    pub fn to_keep(&self) -> String {
        let list = |all: &[String]| all.iter().map(|one| quoted(one)).collect::<Vec<_>>().join(",");
        let flag = |out: &mut String, name: &str, holds: bool| {
            if holds {
                let _ = write!(out, r#","{name}":true"#);
            }
        };
        let row = |ws: &Workspace| {
            let mut out = String::new();
            for (name, text) in [("id", &ws.id), ("project", &ws.project), ("root", &ws.root), ("name", &ws.name), ("folder", &ws.folder), ("branch", &ws.branch)] {
                let _ = write!(out, r#"{}"{name}":{}"#, if out.is_empty() { "{" } else { "," }, quoted(text));
            }
            let _ = write!(out, r#","git":{},"added":{},"terminals":[]"#, ws.git, ws.added);
            if let Some(own) = self.offers.origin(&ws.root) {
                let _ = write!(out, r#","origin":{},"remotes":[{}]"#, quoted(&own.origin), list(&own.remotes));
            }
            if let Some(mark) = self.marks.get(&ws.root) {
                if let Some(color) = mark.hue.and_then(|hue| crate::projects::settings::COLORS.get(hue)) {
                    let _ = write!(out, r#","color":"{color}""#);
                }
                if !mark.letters.is_empty() {
                    let _ = write!(out, r#","mark":{}"#, quoted(&mark.letters));
                }
            }
            flag(&mut out, "archived", self.archived(&ws.root));
            flag(&mut out, "missing", self.missing.contains(&ws.root));
            out + "}"
        };
        let rows: Vec<_> = self.mains().map(row).collect();
        let mut out = format!(r#"{{"version":1,"workspaces":[{}],"agents":[{}],"taskAgents":[{}],"chatAgents":[{}]"#, rows.join(","), list(&self.agents), list(&self.task_agents), list(&self.chat_agents));
        for (name, holds) in [("workspaceTasks", self.tasks), ("sharedWorkspaces", self.named_workspaces), ("setups", self.setups), ("agentModels", self.agent_models), ("uploads", self.uploads), ("startKeys", self.start_keys), ("tempProjects", self.temps)] {
            flag(&mut out, name, holds);
        }
        if let Some(profiles) = &self.profiles {
            let profile = |one: &Profile| {
                let mut out = format!(r#"{{"id":{},"agent":"{}","title":{},"name":{},"model":{},"effort":{}"#, quoted(&one.id), one.agent.name(), quoted(&one.title), quoted(&one.name), quoted(&one.model), quoted(&one.effort));
                if let Some(colour) = one.colour.and_then(|colour| crate::profiles::COLOURS.get(colour)) {
                    let _ = write!(out, r#","colour":"{colour}""#);
                }
                flag(&mut out, "hidden", one.hidden);
                out + "}"
            };
            let _ = write!(out, r#","profiles":[{}]"#, profiles.iter().map(profile).collect::<Vec<_>>().join(","));
        }
        out + "}"
    }

    /// The same read back. It is not the list of a computer that is there:
    /// nothing may take what it lacks for gone.
    pub fn kept(line: &str) -> Option<Projects> {
        let mut projects = Projects::default();
        projects.take_in(decode(line)?);
        projects.ready = false;
        Some(projects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_projects_of_a_computer_read_back_as_new_work_needs_them() {
        let told = listed_as(
            r#"{"version":1,"begin":1,"agents":["claude","codex"],"taskAgents":["claude","codex"],"chatAgents":["claude"],"tempProjects":true,"workspaceTasks":true,
            "profiles":[{"id":"claude","agent":"claude","title":"Claude Code"},{"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","arguments":"--token hush","home":"/home/ada/hush","environment":["HUSH"],"model":"claude-opus-5-6","effort":"high","colour":"teal","hidden":true}],"workspaces":[
            {"id":"a","project":"orbit","root":"/home/ada/orbit","name":"orbit","folder":"/home/ada/orbit","git":true,"branch":"main","terminals":[1],"origin":"github.com/ada/orbit","remotes":["github.com/bob/orbit"],"color":"teal","mark":"Ob","setup":{"command":"./secret.sh","state":"done"}},
            {"id":"b","project":"orbit","root":"/home/ada/orbit","name":"Fix the login","folder":"/home/ada/w/login","git":true,"branch":"ms/login","terminals":[2],"origin":"github.com/ada/orbit"},
            {"id":"c","project":"hava-durumu","root":"/home/ada/a/hava-durumu","name":"hava-durumu","folder":"/home/ada/a/hava-durumu","git":false,"branch":"","terminals":[],"archived":true},
            {"id":"d","project":"hava-durumu","root":"/home/ada/b/hava-durumu","name":"Hava “durumu”","folder":"/home/ada/b/hava-durumu","git":true,"branch":"ağ","terminals":[],"missing":true}],
            "temps":[{"id":"t","project":"","root":"/home/ada","name":"ada","folder":"/home/ada","git":false,"branch":"","terminals":[3]}],
            "coming":[{"id":"e","key":"k","folder":"/home/ada/gum","title":"gum","address":"github.com/charm/gum","state":"cloning","since":1}]}"#,
        );
        let line = told.to_keep();
        assert!(!line.contains('\n'));
        // Neither its work nor what runs there, nor what its agents are given.
        for other in ["login", "secret", "gum", "temps", "hush", "HUSH"] {
            assert!(!line.contains(other), "{other}: {line}");
        }
        let kept = Projects::kept(&line).unwrap();
        assert_eq!(kept.to_keep(), line);
        let rows = |projects: &Projects| projects.mains().map(|ws| (ws.root.clone(), ws.project.clone(), ws.name.clone(), ws.branch.clone(), ws.has_git(), ws.shared_prefix)).collect::<Vec<_>>();
        assert_eq!(rows(&kept), rows(&told));
        let root = "/home/ada/orbit";
        assert_eq!((kept.offers.origin(root), kept.marks.get(root)), (told.offers.origin(root), told.marks.get(root)));
        assert!(kept.archived("/home/ada/a/hava-durumu") && kept.missing.contains("/home/ada/b/hava-durumu"));
        // Who starts there is named as before.
        assert_eq!((&kept.agents, &kept.task_agents, &kept.chat_agents, kept.tasks, kept.temps, kept.uploads), (&told.agents, &told.task_agents, &told.chat_agents, true, true, false));
        let who = |projects: &Projects| projects.profiles.iter().flatten().map(|one| (one.id.clone(), one.title.clone(), one.model.clone(), one.effort.clone(), one.colour, one.hidden)).collect::<Vec<_>>();
        assert!(who(&kept).len() == 2 && who(&kept) == who(&told));
        // It is no computer that answered, of whatever Moonship.
        assert!(!kept.ready && kept.offers.arriving.is_empty());
        assert!(Projects::kept(&line[..line.len() - 3]).is_none() && Projects::kept("").is_none());
    }
}
