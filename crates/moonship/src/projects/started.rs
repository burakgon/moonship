//! What the starts on this computer were last made with: per project, the
//! profile and, for a new workspace, the place; and the profile last
//! started at all. Kept beside the projects' own file, so that every
//! window, phone and the CLI opens the next start as the last one was
//! made, also after the Core started again.
//!
//! Since 0.29 a project may also say what it always starts with, the
//! profile and the place, which win over the last until taken off: a list
//! tells them as what the next start opens on, so that a window or a phone
//! of before follows them too, and apart, so that one of now says so.
//!
//! The computer says what every other project starts with: what Settings
//! has for all projects, already worked out, so that a phone opens on what
//! the window opens on and never on what was used last.
use super::repositories::{follow, holds};
use super::small;
use crate::json::{self, Kind, Value, quoted};
use std::collections::BTreeMap;

/// A new workspace on a branch of its own: fresh, here or from another.
pub const BRANCH: &str = "branch";
/// A new workspace in the project's own folder.
pub const FOLDER: &str = "folder";
/// What Settings calls new work that starts no agent.
pub const TERMINAL: &str = "terminal";

/// What a project was last started with. Each part only where known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Last {
    /// A profile's id, as the list of profiles has it; empty where the
    /// last new workspace was a Terminal only.
    pub profile: Option<String>,
    /// [`BRANCH`] or [`FOLDER`]: where the last new workspace was made.
    pub place: Option<String>,
    /// The profile it always starts with, where a person said one.
    pub always: Option<String>,
    /// The place every new workspace of it is made at, where one was said.
    pub always_place: Option<String>,
}

/// Every project's, by its root, and the computer's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Started {
    pub computer: Option<String>,
    pub projects: BTreeMap<String, Last>,
}

/// Where new work goes in a project that says nothing of its own, as this
/// computer's settings have it: the project's own folder, unless a person
/// chose a branch.
pub fn usual_place(settings: &crate::settings::Settings) -> &'static str {
    if settings.new_work_place == BRANCH { BRANCH } else { FOLDER }
}

/// The file it is kept in, beside the projects' own.
pub(super) const FILE: &str = ".started";

/// What is kept; nothing where nothing was started yet or the file cannot
/// be read.
pub fn load() -> Started {
    Started::read(&small::load(FILE))
}

fn change(moved: small::Moved, with: impl Fn(&mut Started)) -> Result<(), String> {
    small::change(FILE, moved, Started::read, Started::text, |all| {
        with(all);
        Ok(())
    })
}

/// Notes a start in the project at `root`: of `profile` (empty for a
/// Terminal only) where it is said, made at `place` where it was a new
/// workspace. Each is kept apart: a tab never takes the place away.
pub fn note(root: &str, profile: Option<&str>, place: Option<&str>) -> Result<(), String> {
    change(None, |all| {
        let last = all.projects.entry(root.to_owned()).or_default();
        if let Some(profile) = profile {
            last.profile = Some(profile.to_owned());
            if !profile.is_empty() {
                all.computer = Some(profile.to_owned());
            }
        }
        if let Some(place) = place {
            last.place = Some(place.to_owned());
        }
    })
}

/// The folder of the project at `from` is at `to` now: what was said or
/// started there since comes first.
pub(super) fn moved(from: &str, to: &str) -> Result<(), String> {
    change(Some((from, to)), |all| {
        let (came, own): (BTreeMap<_, _>, BTreeMap<_, _>) = std::mem::take(&mut all.projects).into_iter().partition(|(root, _)| holds(from, root));
        all.projects = own;
        for (mut root, came) in came {
            follow(&mut root, from, to);
            let last = all.projects.entry(root).or_default();
            for (own, came) in [(&mut last.profile, came.profile), (&mut last.place, came.place), (&mut last.always, came.always), (&mut last.always_place, came.always_place)] {
                *own = own.take().or(came);
            }
        }
    })
}

/// Has the project at `root` always start with `value` as `key` says:
/// `profile` and a profile's id, or `place` and [`BRANCH`] or [`FOLDER`];
/// an empty value, or `none`, takes it off.
pub fn always(root: &str, key: &str, value: &str) -> Result<(), String> {
    let value = if value == "none" { "" } else { value };
    match key {
        "profile" if !value.is_empty() && crate::profiles::named(value).is_none() => return Err(format!("{value:?} is not a profile, as claude@work")),
        "place" if ![BRANCH, FOLDER, ""].contains(&value) => return Err(format!("a project's work goes to its {FOLDER} or a {BRANCH} of its own, not {value:?}")),
        "profile" | "place" => {}
        _ => return Err(format!("a project always starts with a profile or a place, not {key:?}")),
    }
    let said = (!value.is_empty()).then(|| value.to_owned());
    change(None, |all| {
        let last = all.projects.entry(root.to_owned()).or_default();
        if key == "profile" { last.always.clone_from(&said) } else { last.always_place.clone_from(&said) }
    })
}

/// What the projects on this computer always start with, as JSON: each
/// that says one, by its root, or only the one at `root` where it is said.
pub fn always_json(all: &Started, root: Option<&str>) -> String {
    let rows: Vec<String> = all
        .projects
        .iter()
        .filter(|(at, last)| root.is_none_or(|root| root == at.as_str()) && (last.always.is_some() || last.always_place.is_some()))
        .map(|(at, last)| {
            let parts = [("profile", &last.always), ("place", &last.always_place)].into_iter().filter_map(|(key, value)| Some(format!(",{}:{}", quoted(key), quoted(value.as_ref()?)))).collect::<String>();
            format!(r#"{{"root":{}{parts}}}"#, quoted(at))
        })
        .collect();
    format!(r#"{{"always":[{}]}}"#, rows.join(","))
}

/// The profile a start of `argv` goes through: as this computer's profiles
/// say, else the agent its first word names, as installed. None for a
/// shell or any other program.
pub fn profile_of(argv: &[String]) -> Option<String> {
    if let Ok(Some(start)) = crate::profiles::read().start(argv, None, "") {
        return Some(start.id);
    }
    word(argv.first()?)
}

/// The profile a first word names: `claude`, `claude@work`,
/// `agent:claude@work`, `chat:claude`, or the path of an agent's program.
pub fn word(first: &str) -> Option<String> {
    let said = first.split_once(':').filter(|(form, _)| matches!(*form, "agent" | "chat")).map_or(first, |(_, word)| word);
    let said = said.rsplit('/').next()?;
    let (name, slug) = said.split_once('@').unwrap_or((said, ""));
    let agent = crate::agents::OFFERED.into_iter().find(|agent| agent.name() == name || agent.chat_name() == name)?;
    Some(if slug.is_empty() { agent.name().to_owned() } else { format!("{}@{slug}", agent.name()) })
}

impl Last {
    fn json(&self) -> String {
        let parts: Vec<String> = [("profile", &self.profile), ("place", &self.place), ("always", &self.always), ("alwaysPlace", &self.always_place)]
            .into_iter()
            .filter_map(|(key, value)| Some(format!("{}:{}", quoted(key), quoted(value.as_ref()?))))
            .collect();
        format!("{{{}}}", parts.join(","))
    }

    /// As a list tells it: what the next start opens on first, what the
    /// project always starts with in place of the last where it says one,
    /// then that apart.
    fn told(&self) -> String {
        let opens = Last { profile: self.always.clone().or_else(|| self.profile.clone()), place: self.always_place.clone().or_else(|| self.place.clone()), ..self.clone() };
        opens.json()
    }

    fn read(value: &Value) -> Self {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let place = |key: &str| text(key).filter(|place| place == BRANCH || place == FOLDER);
        Self { profile: text("profile"), place: place("place"), always: text("always").filter(|id| crate::profiles::named(id).is_some()), always_place: place("alwaysPlace") }
    }
}

impl Started {
    fn read(text: &str) -> Self {
        let mut out = Self::default();
        let Some(value) = json::parse(text) else { return out };
        out.computer = value.get("computer").and_then(Value::as_str).map(str::to_owned);
        if let Some(Value { kind: Kind::Object(members), .. }) = value.get("projects") {
            for member in members {
                out.projects.insert(member.name.clone(), Last::read(&member.value));
            }
        }
        out
    }

    fn text(&self) -> String {
        let rows: Vec<String> = self.projects.iter().map(|(root, last)| format!("{}:{}", quoted(root), last.json())).collect();
        let computer = self.computer.as_ref().map(|profile| format!(r#""computer":{},"#, quoted(profile))).unwrap_or_default();
        format!("{{\"version\":1,{computer}\"projects\":{{{}}}}}\n", rows.join(","))
    }

    /// What the row of the project at `root` adds to a list: nothing where
    /// nothing was started there.
    pub fn row(&self, root: &str) -> String {
        self.projects
            .get(root)
            .filter(|last| last.profile.is_some() || last.place.is_some() || last.always.is_some() || last.always_place.is_some())
            .map(|last| format!(r#","lastStart":{}"#, last.told()))
            .unwrap_or_default()
    }

    /// What a list says of the computer: the profile last started there,
    /// where one was; where new work goes in every project that says nothing
    /// of its own, always told, in `place`, as its settings have it; and as
    /// `always` the profile it starts with there. That it says it at all
    /// tells that it notes starts, and that it says `always` that a model
    /// and an effort chosen for a start stay that start's.
    pub fn computer(&self, settings: &crate::settings::Settings, always: String) -> String {
        let last = Last { profile: self.computer.clone(), place: Some(usual_place(settings).to_owned()), always: Some(always), ..Last::default() };
        format!(r#","lastStart":{}"#, last.json())
    }
}

/// The profile new work starts with where a project says none of its own:
/// `chosen` as Settings has it for all projects, where pickers show it;
/// else the first they show of `offered`. Empty for a Terminal only, as
/// chosen or because there is nothing else to show.
pub fn opens_on(chosen: &str, offered: &[crate::profiles::Profile]) -> String {
    if chosen == TERMINAL {
        return String::new();
    }
    let mut shown = offered.iter().filter(|profile| !profile.is_hidden()).map(crate::profiles::Profile::id);
    let first = shown.clone().next();
    shown.find(|id| id == chosen).or(first).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_is_named_by_its_profile_whatever_word_it_was_made_with() {
        for (first, id) in [
            ("claude", Some("claude")),
            ("/opt/bin/codex", Some("codex")),
            ("agent:claude@work", Some("claude@work")),
            ("chat:claude", Some("claude")),
            ("chat:antigravity", Some("agy")),
            ("chat:claude@work", Some("claude@work")),
            ("/bin/zsh", None),
            ("vim", None),
        ] {
            assert_eq!(word(first).as_deref(), id, "{first}");
        }
    }

    #[test]
    fn what_is_kept_reads_back_and_a_tab_keeps_the_place() {
        let mut all = Started::default();
        all.projects.insert("/work/orbit".into(), Last { profile: Some("claude@work".into()), place: Some(BRANCH.into()), ..Last::default() });
        all.projects.insert("/work/atlas \"x\"".into(), Last { profile: Some(String::new()), ..Last::default() });
        all.computer = Some("claude@work".into());
        assert_eq!(Started::read(&all.text()), all);
        assert_eq!(all.row("/work/orbit"), r#","lastStart":{"profile":"claude@work","place":"branch"}"#);
        assert_eq!(all.row("/work/atlas \"x\""), r#","lastStart":{"profile":""}"#);
        assert_eq!(all.row("/work/other"), "");
        // Where new work goes is always told of the computer: the project's
        // own folder where nothing is set, a branch only where one was.
        let set = |place: &str| crate::settings::Settings { new_work_place: place.into(), ..Default::default() };
        assert_eq!(all.computer(&set(""), "codex".into()), r#","lastStart":{"profile":"claude@work","place":"folder","always":"codex"}"#);
        assert_eq!(all.computer(&set("folder"), "codex".into()), all.computer(&set(""), "codex".into()));
        assert_eq!(Started::default().computer(&set("branch"), String::new()), r#","lastStart":{"place":"branch","always":""}"#);
        // A place that is not one of the two is none.
        let odd = Started::read(r#"{"version":1,"projects":{"/a":{"place":"elsewhere","profile":"pi"}}}"#);
        assert_eq!(odd.projects["/a"], Last { profile: Some("pi".into()), ..Last::default() });
    }

    #[test]
    fn new_work_opens_on_the_profile_chosen_for_all_projects_where_pickers_show_it_else_on_the_first_they_show() {
        let profiles = crate::profiles::Profiles::parse("[claude]\nhidden = yes\n[claude@work]\n[codex@night]\n[codex@old]\nhidden = yes\n");
        let offered = profiles.offered(&[crate::agents::Agent::Claude, crate::agents::Agent::Codex]);
        for (chosen, opens) in [("codex@night", "codex@night"), ("codex", "codex"), (TERMINAL, ""), ("", "claude@work"), ("codex@old", "claude@work"), ("codex@gone", "claude@work"), ("claude", "claude@work"), ("pi", "claude@work")] {
            assert_eq!(opens_on(chosen, &offered), opens, "{chosen}");
        }
        assert_eq!(opens_on("claude", &[]), "");
    }

    #[test]
    fn what_a_project_always_starts_with_is_what_a_list_opens_on_and_is_told_apart() {
        let mut all = Started::default();
        all.projects.insert("/work/orbit".into(), Last { profile: Some("claude".into()), place: Some(BRANCH.into()), always: Some("claude@work".into()), always_place: Some(FOLDER.into()) });
        all.projects.insert("/work/atlas".into(), Last { always_place: Some(BRANCH.into()), ..Last::default() });
        // Kept as it is, with the last start beside it.
        assert_eq!(Started::read(&all.text()), all);
        // An earlier window or phone reads what the next start opens on.
        assert_eq!(all.row("/work/orbit"), r#","lastStart":{"profile":"claude@work","place":"folder","always":"claude@work","alwaysPlace":"folder"}"#);
        assert_eq!(all.row("/work/atlas"), r#","lastStart":{"place":"branch","alwaysPlace":"branch"}"#);
        assert_eq!(always_json(&all, None), r#"{"always":[{"root":"/work/atlas","place":"branch"},{"root":"/work/orbit","profile":"claude@work","place":"folder"}]}"#);
        assert_eq!(always_json(&all, Some("/work/none")), r#"{"always":[]}"#);
    }
}
