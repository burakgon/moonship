//! Adding a Plugin a person allowed, turning it off and on, and taking it
//! away: its files in Moonship's folder of Plugins, and its skills as links
//! where agents read skills (ADR-0080).

use super::manifest::{self, Manifest, Run};
use super::store::{self, Kept};
use std::path::{Path, PathBuf};

/// Where agents read skills: Claude Code in its folder and in that of each
/// of its Profiles, the others in the one they share.
#[derive(Debug, Clone)]
pub struct Homes {
    pub claude: Vec<PathBuf>,
    pub shared: PathBuf,
}

impl Homes {
    pub fn here() -> Result<Homes, String> {
        use crate::agents::Agent;
        let mut claude: Vec<PathBuf> = Agent::Claude.home().into_iter().collect();
        for profile in crate::profiles::read().offered(&[Agent::Claude]) {
            if let Some(home) = profile.keeps().filter(|home| !claude.contains(home)) {
                claude.push(home);
            }
        }
        let shared = Agent::Codex.skill().and_then(|skill| Some(skill.parent()?.parent()?.to_owned())).ok_or("there is no home folder")?;
        Ok(Homes { claude, shared })
    }
}

/// Moonship's Plugins on this computer.
#[derive(Debug, Clone)]
pub struct Plugins {
    /// Each Plugin's files in a folder of its id, beside what was allowed of
    /// it in `<id>.kept`.
    pub folder: PathBuf,
    /// What each Plugin's commands keep, in a folder of its id.
    pub data: PathBuf,
    pub homes: Homes,
}

/// What a person is asked to allow.
#[derive(Debug)]
pub struct Offer<'a> {
    pub manifest: &'a Manifest,
    pub source: &'a str,
    pub commit: &'a str,
    pub sum: &'a str,
    /// Every file, by its path.
    pub paths: Vec<String>,
    /// Against what was allowed before, each file `+` new, `-` gone or `~`
    /// changed; empty for a Plugin not here before.
    pub changed: Vec<String>,
    pub before: Option<&'a Kept>,
}

/// What came of adding, or of turning off or on: the places its skills
/// were linked at, or taken from.
#[derive(Debug)]
pub struct Added {
    pub id: String,
    pub on: bool,
    pub linked: Vec<PathBuf>,
    /// Places where something of the person's is, which stays.
    pub kept_back: Vec<PathBuf>,
}

impl Plugins {
    /// Beside Restore's file, as what a person said of agent setup is: of
    /// this computer, never carried with the settings (ADR-0072).
    pub fn here() -> Result<Plugins, String> {
        let state = crate::restore::path().and_then(|path| Some(path.parent()?.to_owned())).ok_or("there is no home folder")?;
        Ok(Plugins { folder: state.join("plugins"), data: state.join("plugin-data"), homes: Homes::here()? })
    }

    pub fn root(&self, id: &str) -> PathBuf {
        self.folder.join(id)
    }

    fn kept_file(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{id}.kept"))
    }

    pub fn kept(&self, id: &str) -> Option<Kept> {
        if !manifest::valid_id(id) {
            return None;
        }
        std::fs::read_to_string(self.kept_file(id)).ok().and_then(|text| Kept::parse(&text))
    }

    pub fn keep(&self, id: &str, kept: &Kept) -> Result<(), String> {
        write(&self.kept_file(id), kept.text().as_bytes())
    }

    fn chosen_file(&self, id: &str) -> PathBuf {
        self.data.join(id).join("chosen")
    }

    /// The agent last chosen for command `command` of Plugin `id`.
    pub fn last(&self, id: &str, command: &str) -> Option<String> {
        let text = std::fs::read_to_string(self.chosen_file(id)).ok()?;
        text.lines().find_map(|line| Some(line.strip_prefix(command)?.strip_prefix(" = ")?.to_owned()))
    }

    pub fn chose(&self, id: &str, command: &str, agent: &str) -> Result<(), String> {
        let text = std::fs::read_to_string(self.chosen_file(id)).unwrap_or_default();
        let mut lines: Vec<&str> = text.lines().filter(|line| line.split_once(" = ").is_none_or(|(of, _)| of != command)).collect();
        let line = format!("{command} = {agent}");
        lines.push(&line);
        write(&self.chosen_file(id), format!("{}\n", lines.join("\n")).as_bytes())
    }

    /// Whether Plugin `id` is as it was allowed: its files have the sum kept.
    pub fn as_allowed(&self, id: &str, kept: &Kept) -> bool {
        store::sum(&self.root(id)).ok().as_deref() == Some(kept.sum.as_str())
    }

    pub fn manifest(&self, id: &str) -> Result<Manifest, String> {
        read_manifest(&self.root(id))
    }

    /// Every Plugin here, by its id.
    pub fn list(&self) -> Vec<(Manifest, Kept)> {
        let Ok(entries) = std::fs::read_dir(&self.folder) else { return Vec::new() };
        let mut ids: Vec<String> = entries.flatten().filter_map(|entry| entry.file_name().to_str()?.strip_suffix(".kept").map(str::to_owned)).collect();
        ids.sort();
        ids.into_iter().filter_map(|id| Some((self.manifest(&id).ok()?, self.kept(&id)?))).collect()
    }

    /// Adds the Plugin in `source`, or a newer one of it, once `allow` says
    /// yes to what it offers; nothing of it is kept before.
    pub fn add(&self, source: &Path, from: &str, commit: &str, allow: impl FnOnce(&Offer) -> bool) -> Result<Added, String> {
        let manifest = read_manifest(source)?;
        complete(source, &manifest)?;
        let id = manifest.id.clone();
        // What is offered is summed as it is in `source`; only what has
        // that sum is kept once it is allowed.
        let files = store::files(source)?;
        let sum = store::sum_of(&files);
        let before = self.kept(&id);
        let changed = match (&before, store::files(&self.root(&id))) {
            (Some(_), Ok(old)) => changes(&old, &files),
            _ => Vec::new(),
        };
        let paths: Vec<String> = files.iter().map(|(path, _)| path.clone()).collect();
        let offer = Offer { manifest: &manifest, source: from, commit, sum: &sum, paths, changed, before: before.as_ref() };
        if !allow(&offer) {
            return Err("Nothing was added.".into());
        }
        std::fs::create_dir_all(&self.folder).map_err(|e| e.to_string())?;
        let incoming = self.folder.join(format!(".incoming-{id}"));
        let _ = std::fs::remove_dir_all(&incoming);
        let copied = copy(source, &incoming).and_then(|()| store::sum(&incoming));
        if copied.as_deref() != Ok(sum.as_str()) {
            let _ = std::fs::remove_dir_all(&incoming);
            return Err(copied.err().unwrap_or_else(|| "The plugin changed while it was asked about. Nothing was added.".into()));
        }
        if before.is_some() && let Ok(old) = self.manifest(&id) {
            self.unlink(&old);
        }
        let _ = std::fs::remove_dir_all(self.root(&id));
        std::fs::rename(&incoming, self.root(&id)).map_err(|e| e.to_string())?;
        // One turned off stays off through an update.
        let on = before.is_none_or(|kept| kept.on);
        self.keep(&id, &Kept { source: from.to_owned(), commit: commit.to_owned(), sum, on })?;
        let (linked, kept_back) = if on { self.link(&manifest) } else { (Vec::new(), Vec::new()) };
        Ok(Added { id, on, linked, kept_back })
    }

    /// Turns a Plugin off, taking its skills away, or on again where it is
    /// still as it was allowed.
    pub fn turn(&self, id: &str, on: bool) -> Result<Added, String> {
        let mut kept = self.kept(id).ok_or_else(|| format!("There is no plugin {id} here."))?;
        let manifest = self.manifest(id)?;
        if on && !self.as_allowed(id, &kept) {
            return Err(format!("{id} is no longer as it was allowed: a file of it changed. Run moonship plugin update {id}."));
        }
        kept.on = on;
        self.keep(id, &kept)?;
        let (linked, kept_back) = if on { self.link(&manifest) } else { (self.unlink(&manifest), Vec::new()) };
        Ok(Added { id: id.to_owned(), on, linked, kept_back })
    }

    /// Takes a Plugin away, and what its commands kept where `data` says.
    pub fn remove(&self, id: &str, data: bool) -> Result<(), String> {
        if self.kept(id).is_none() {
            return Err(format!("There is no plugin {id} here."));
        }
        if let Ok(manifest) = self.manifest(id) {
            self.unlink(&manifest);
        }
        std::fs::remove_dir_all(self.root(id)).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) })?;
        std::fs::remove_file(self.kept_file(id)).map_err(|e| e.to_string())?;
        if data {
            let _ = std::fs::remove_dir_all(self.data.join(id));
        }
        Ok(())
    }

    /// Where each skill of `manifest` goes, and the folder it leads to.
    fn places(&self, manifest: &Manifest) -> Vec<(PathBuf, PathBuf)> {
        let for_claude = manifest.agents.is_empty() || manifest.agents.iter().any(|agent| agent == "claude");
        let for_others = manifest.agents.is_empty() || manifest.agents.iter().any(|agent| agent != "claude");
        let mut places = Vec::new();
        for skill in &manifest.skills {
            let name = Manifest::skill_name(skill);
            let target = self.root(&manifest.id).join(skill);
            if for_claude {
                places.extend(self.homes.claude.iter().map(|home| (home.join("skills").join(name), target.clone())));
            }
            if for_others {
                places.push((self.homes.shared.join(name), target.clone()));
            }
        }
        places
    }

    /// Whether the skill called `skill` is where `agent`, a program or a
    /// profile of one, reads skills.
    pub fn skill_linked(&self, manifest: &Manifest, skill: &str, agent: &str) -> bool {
        let claude = agent.split('@').next() == Some("claude");
        self.places(manifest).into_iter().filter(|(place, _)| place.file_name().is_some_and(|name| name == skill)).filter(|(place, _)| claude != place.starts_with(&self.homes.shared)).any(|(place, target)| std::fs::read_link(&place).is_ok_and(|to| to == target))
    }

    /// Puts a link to each skill where it goes: the places linked, and
    /// those where something else is, which stays.
    fn link(&self, manifest: &Manifest) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let (mut linked, mut kept_back) = (Vec::new(), Vec::new());
        for (place, target) in self.places(manifest) {
            if std::fs::symlink_metadata(&place).is_ok() {
                if std::fs::read_link(&place).is_ok_and(|to| to == target) {
                    linked.push(place);
                } else {
                    kept_back.push(place);
                }
                continue;
            }
            let made = place.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::os::unix::fs::symlink(&target, &place));
            if made.is_ok() {
                linked.push(place);
            }
        }
        (linked, kept_back)
    }

    /// Takes the links of Moonship's to the Plugin's skills away, and no
    /// other thing: the places it took them from.
    fn unlink(&self, manifest: &Manifest) -> Vec<PathBuf> {
        let ours = self.root(&manifest.id);
        self.places(manifest).into_iter().filter(|(place, _)| std::fs::read_link(place).is_ok_and(|to| to.starts_with(&ours)) && std::fs::remove_file(place).is_ok()).map(|(place, _)| place).collect()
    }
}

fn read_manifest(root: &Path) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(root.join(manifest::FILE)).map_err(|_| format!("There is no {} in {}.", manifest::FILE, root.display()))?;
    Manifest::parse(&text, env!("CARGO_PKG_VERSION"))
}

/// Whether what `manifest` names is there in `root`.
fn complete(root: &Path, manifest: &Manifest) -> Result<(), String> {
    for skill in &manifest.skills {
        if !root.join(skill).join("SKILL.md").is_file() {
            return Err(format!("{skill} has no SKILL.md."));
        }
    }
    let scripts = manifest.commands.iter().filter_map(|command| match &command.run {
        Run::Script { path } => Some(path),
        Run::Skill { .. } => None,
    });
    for path in scripts.chain(&manifest.icon) {
        if !root.join(path).is_file() {
            return Err(format!("{path} is not a file of the plugin."));
        }
    }
    if let Some(icon) = &manifest.icon {
        let svg = std::fs::read_to_string(root.join(icon)).map_err(|_| format!("{icon} cannot be read."))?;
        super::icon::path_of(&svg)?;
    }
    Ok(())
}

/// Copies `from` to `to` but Git's own, links as links.
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(from).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_name() == ".git" {
            continue;
        }
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_symlink() {
            let link = std::fs::read_link(&source).map_err(|e| e.to_string())?;
            std::os::unix::fs::symlink(link, &target).map_err(|e| e.to_string())?;
        } else if kind.is_dir() {
            copy(&source, &target)?;
        } else {
            std::fs::copy(&source, &target).map_err(|e| format!("{} cannot be copied: {e}", source.display()))?;
        }
    }
    Ok(())
}

/// Each file `+` new, `-` gone or `~` changed from `old` to `new`, by path.
fn changes(old: &[(String, Vec<u8>)], new: &[(String, Vec<u8>)]) -> Vec<String> {
    let mut changed: Vec<(String, char)> = Vec::new();
    for (path, entry) in new {
        match old.iter().find(|(was, _)| was == path) {
            None => changed.push((path.clone(), '+')),
            Some((_, before)) if before != entry => changed.push((path.clone(), '~')),
            Some(_) => {}
        }
    }
    changed.extend(old.iter().filter(|(path, _)| !new.iter().any(|(now, _)| now == path)).map(|(path, _)| (path.clone(), '-')));
    changed.sort();
    changed.into_iter().map(|(path, sign)| format!("{sign} {path}")).collect()
}

/// Writes `bytes` at `path` whole or not at all.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    crate::projects::tools::write_whole(path, bytes).map_err(|e| format!("{} cannot be written: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::store::tests::Lab;

    const MANIFEST: &str = r#"{"api": 1, "moonship": ">=0.48", "id": "sweeper", "name": "Sweeper", "version": "0.1.0",
        "skills": ["skills/sweeper"],
        "commands": [{"id": "detect", "name": "Detect", "script": "skills/sweeper/detect.sh"}]}"#;

    fn plugins(lab: &Lab) -> Plugins {
        Plugins { folder: lab.at("config/plugins"), data: lab.at("state/plugins"), homes: Homes { claude: vec![lab.at(".claude"), lab.at("work/.claude")], shared: lab.at(".agents/skills") } }
    }

    fn source(lab: &Lab, manifest: &str) -> PathBuf {
        lab.write("source/moonship-plugin.json", manifest);
        lab.write("source/skills/sweeper/SKILL.md", "---\nname: sweeper\n---\n");
        lab.write("source/skills/sweeper/detect.sh", "echo found");
        lab.at("source")
    }

    fn link(lab: &Lab, path: &str) -> Option<PathBuf> {
        std::fs::read_link(lab.at(path)).ok()
    }

    #[test]
    fn an_allowed_plugin_is_kept_and_its_skill_is_where_every_agent_reads_skills() {
        let lab = Lab::new("add");
        let plugins = plugins(&lab);
        let added = plugins.add(&source(&lab, MANIFEST), "/somewhere/sweeper", "", |offer| offer.manifest.id == "sweeper" && offer.paths.len() == 3).unwrap();
        assert_eq!(added.id, "sweeper");
        let skill = lab.at("config/plugins/sweeper/skills/sweeper");
        assert_eq!(link(&lab, ".claude/skills/sweeper"), Some(skill.clone()));
        assert_eq!(link(&lab, "work/.claude/skills/sweeper"), Some(skill.clone()));
        assert_eq!(link(&lab, ".agents/skills/sweeper"), Some(skill));
        let kept = plugins.kept("sweeper").unwrap();
        assert_eq!((kept.source.as_str(), kept.on), ("/somewhere/sweeper", true));
        assert_eq!(kept.sum, crate::plugins::store::sum(&lab.at("config/plugins/sweeper")).unwrap());
        assert_eq!(plugins.list().into_iter().map(|(manifest, _)| manifest.id).collect::<Vec<_>>(), ["sweeper"]);
    }

    #[test]
    fn a_plugin_not_allowed_leaves_nothing() {
        let lab = Lab::new("declined");
        let plugins = plugins(&lab);
        assert_eq!(plugins.add(&source(&lab, MANIFEST), "/x", "", |_| false).unwrap_err(), "Nothing was added.");
        assert!(!lab.at("config/plugins/sweeper").exists());
        assert!(link(&lab, ".claude/skills/sweeper").is_none());
    }

    #[test]
    fn a_skill_of_the_persons_own_at_that_place_stays() {
        let lab = Lab::new("own");
        lab.write(".claude/skills/sweeper/SKILL.md", "mine");
        let plugins = plugins(&lab);
        let added = plugins.add(&source(&lab, MANIFEST), "/x", "", |_| true).unwrap();
        assert_eq!(std::fs::read_to_string(lab.at(".claude/skills/sweeper/SKILL.md")).unwrap(), "mine");
        assert!(added.kept_back.contains(&lab.at(".claude/skills/sweeper")));
        assert!(link(&lab, ".agents/skills/sweeper").is_some());
    }

    #[test]
    fn off_takes_the_skills_away_on_brings_them_back_and_remove_keeps_what_was_found_unless_asked() {
        let lab = Lab::new("lifecycle");
        let plugins = plugins(&lab);
        plugins.add(&source(&lab, MANIFEST), "/x", "", |_| true).unwrap();
        plugins.turn("sweeper", false).unwrap();
        assert!(link(&lab, ".claude/skills/sweeper").is_none() && link(&lab, ".agents/skills/sweeper").is_none());
        assert!(!plugins.kept("sweeper").unwrap().on);
        plugins.turn("sweeper", true).unwrap();
        assert!(link(&lab, ".claude/skills/sweeper").is_some());
        lab.write("state/plugins/sweeper/machine.json", "{}");
        plugins.remove("sweeper", false).unwrap();
        assert!(!lab.at("config/plugins/sweeper").exists() && link(&lab, ".agents/skills/sweeper").is_none());
        assert!(lab.at("state/plugins/sweeper/machine.json").exists());
        assert!(plugins.kept("sweeper").is_none());
        plugins.add(&source(&lab, MANIFEST), "/x", "", |_| true).unwrap();
        plugins.remove("sweeper", true).unwrap();
        assert!(!lab.at("state/plugins/sweeper").exists());
    }

    #[test]
    fn an_update_offers_what_changed_against_what_was_allowed() {
        let lab = Lab::new("update");
        let plugins = plugins(&lab);
        plugins.add(&source(&lab, MANIFEST), "/x", "", |_| true).unwrap();
        lab.write("source/skills/sweeper/detect.sh", "echo more");
        lab.write("source/skills/sweeper/NEW.md", "new");
        let mut seen = Vec::new();
        plugins.add(&lab.at("source"), "/x", "", |offer| {
            seen = offer.changed.clone();
            true
        }).unwrap();
        assert_eq!(seen, ["+ skills/sweeper/NEW.md", "~ skills/sweeper/detect.sh"]);
        assert_eq!(std::fs::read_to_string(lab.at("config/plugins/sweeper/skills/sweeper/detect.sh")).unwrap(), "echo more");
    }

    #[test]
    fn an_update_keeps_a_plugin_off_and_one_changed_on_the_disk_is_not_turned_on() {
        let lab = Lab::new("update-off");
        let plugins = plugins(&lab);
        plugins.add(&source(&lab, MANIFEST), "/x", "", |_| true).unwrap();
        plugins.turn("sweeper", false).unwrap();
        lab.write("source/skills/sweeper/SKILL.md", "---\nname: sweeper\n---\nmore\n");
        let updated = plugins.add(&lab.at("source"), "/x", "", |_| true).unwrap();
        assert!(!updated.on && !plugins.kept("sweeper").unwrap().on);
        assert!(link(&lab, ".claude/skills/sweeper").is_none());
        lab.write("config/plugins/sweeper/skills/sweeper/SKILL.md", "changed by somebody");
        assert_eq!(plugins.turn("sweeper", true).unwrap_err(), "sweeper is no longer as it was allowed: a file of it changed. Run moonship plugin update sweeper.");
        assert!(link(&lab, ".claude/skills/sweeper").is_none());
    }

    #[test]
    fn a_skill_with_no_skill_file_or_a_missing_script_is_refused() {
        let lab = Lab::new("missing");
        let plugins = plugins(&lab);
        let root = source(&lab, MANIFEST);
        std::fs::remove_file(root.join("skills/sweeper/detect.sh")).unwrap();
        assert_eq!(plugins.add(&root, "/x", "", |_| true).unwrap_err(), "skills/sweeper/detect.sh is not a file of the plugin.");
        std::fs::remove_file(root.join("skills/sweeper/SKILL.md")).unwrap();
        assert_eq!(plugins.add(&root, "/x", "", |_| true).unwrap_err(), "skills/sweeper has no SKILL.md.");
    }

    #[test]
    fn a_plugin_for_codex_alone_is_not_given_to_claude_code() {
        let lab = Lab::new("codex");
        let plugins = plugins(&lab);
        let manifest = MANIFEST.replace(r#""skills":"#, r#""agents": ["codex"], "skills":"#);
        plugins.add(&source(&lab, &manifest), "/x", "", |_| true).unwrap();
        assert!(link(&lab, ".claude/skills/sweeper").is_none());
        assert!(link(&lab, ".agents/skills/sweeper").is_some());
    }
}
