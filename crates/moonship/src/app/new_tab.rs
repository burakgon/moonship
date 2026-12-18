//! The profiles of a computer, as it tells them: an agent as it was set up
//! there, what its plan has left in words and tones, and the words a start
//! of one sends its computer. The agent picker (`agent_picker.rs`) shows
//! and starts them; the Agents card and the bottom bar read them too.
use super::{
    projects::{array, text},
    theme::{Rgb, Theme},
};
use crate::agents::Agent;
use crate::json::Value;
use crate::usage::{Kind, Problem, Usage};
use std::sync::OnceLock;

/// A profile as its computer tells it: an agent as it was set up there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub agent: Agent,
    /// How a person calls it: the agent, and its own name.
    pub title: String,
    /// The name it was given; none for the agent as it is installed.
    pub name: String,
    /// What it adds to the agent's command, as written.
    pub arguments: String,
    /// Where it keeps its own login; none for the agent's usual home.
    pub home: String,
    /// What it starts with where a start names none.
    pub model: String,
    pub effort: String,
    /// The names of the variables it adds to the agent's environment, as
    /// told: never their values.
    pub environment: Vec<String>,
    /// The program it runs in place of the one installed, as written; none
    /// for that one.
    pub program: String,
    /// The first profile of the sign-in it uses, and the first it is one
    /// reading of its plan with: none where its computer tells neither, as
    /// one of before 0.27, where each is its own.
    pub sign_in: String,
    pub usage_of: String,
}

/// The profiles an answer has, `projects list`'s or that to `profiles`:
/// none where it has no such key, as a computer of before 0.25 answers.
/// One that is not whole is left out, the others stay.
pub fn profiles(root: &Value) -> Option<Vec<Profile>> {
    let listed = array(root, "profiles")?;
    let profile = |v: &Value| {
        let (id, title) = (text(v, "id")?, text(v, "title")?);
        (!id.is_empty() && !title.is_empty()).then_some(())?;
        let said = |key: &str| text(v, key).unwrap_or_default();
        let environment = array(v, "environment").unwrap_or_default().iter().filter_map(|name| name.as_str().filter(|name| !name.is_empty() && !name.chars().any(char::is_control))).map(str::to_owned).collect();
        Some(Profile { id, agent: Agent::offered(&text(v, "agent")?)?, title, name: said("name"), arguments: said("arguments"), home: said("home"), model: said("model"), effort: said("effort"), environment, program: said("program"), sign_in: said("signIn"), usage_of: said("usageOf") })
    };
    Some(listed.iter().filter_map(profile).take(64).collect())
}

/// What a computer says its starts were last made with, since 0.27: the
/// profile of each project's last start, by the project's root, and of
/// its last start at all. A computer of before says none of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastStart {
    pub computer: Option<String>,
    /// By the root of each project that says one: empty where its last
    /// new workspace was a Terminal only.
    pub projects: Vec<(String, String)>,
    /// By the root of each project that says it: whether its last new
    /// workspace worked in the project's folder, or on a branch of its own.
    pub places: Vec<(String, bool)>,
}

impl LastStart {
    /// From `projects list`'s answer: none where it has no `lastStart`.
    pub fn read(root: &Value) -> Option<Self> {
        let computer = root.get("lastStart")?;
        let projects = array(root, "workspaces")
            .unwrap_or_default()
            .iter()
            .filter_map(|row| Some((text(row, "root")?, text(row.get("lastStart")?, "profile")?)))
            .collect();
        let places = array(root, "workspaces")
            .unwrap_or_default()
            .iter()
            .filter_map(|row| {
                let folder = match text(row.get("lastStart")?, "place")?.as_str() {
                    "folder" => true,
                    "branch" => false,
                    _ => return None,
                };
                Some((text(row, "root")?, folder))
            })
            .collect();
        Some(Self { computer: text(computer, "profile").filter(|id| !id.is_empty()), projects, places })
    }

    /// The project at `root` was started with `profile` from this window,
    /// and so the computer: what a start opens on from now.
    pub fn started(&mut self, root: &str, profile: &str) {
        if profile.is_empty() {
            return;
        }
        self.computer = Some(profile.to_owned());
        if root.is_empty() {
            return;
        }
        let mut known = false;
        for (_, id) in self.projects.iter_mut().filter(|(at, _)| at == root) {
            *id = profile.to_owned();
            known = true;
        }
        if !known {
            self.projects.push((root.to_owned(), profile.to_owned()));
        }
    }

    /// The profile the project at `root` was last started with, as said:
    /// empty for a Terminal only, which the page opens on again.
    pub fn of_project(&self, root: &str) -> Option<&str> {
        self.projects.iter().find(|(at, _)| at == root).map(|(_, id)| id.as_str())
    }

    /// Whether the last new workspace of the project at `root` worked in
    /// its folder; none where it is not known.
    pub fn in_folder(&self, root: &str) -> Option<bool> {
        self.places.iter().find(|(at, _)| at == root).map(|(_, folder)| *folder)
    }

    /// The profile a start in the project at `root` opens on: the one
    /// that project was last started with, where `profiles` still has it;
    /// else the one the computer was; else none.
    pub fn profile<'a>(&'a self, root: &str, profiles: &[Profile]) -> Option<&'a str> {
        let listed = |id: &&str| profiles.iter().any(|profile| profile.id == *id);
        let project = self.projects.iter().find(|(at, _)| at == root).map(|(_, id)| id.as_str());
        project.filter(listed).or_else(|| self.computer.as_deref().filter(listed))
    }
}

/// What a profile's plan has left, as its computer told it.
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    /// Its windows, and the one to show beside a start of it.
    Left(Usage, Option<usize>),
    Problem(Problem),
}

/// An answer of `usage::of`, here or there; none where it says nothing
/// this window reads.
pub fn told(answer: &str) -> Option<Told> {
    if let Some(usage) = Usage::parse(answer) {
        let show = crate::chat::js::J::parse(answer)?.num("show").filter(|at| *at >= 0.0).map(|at| at as usize).filter(|at| *at < usage.windows.len());
        return Some(Told::Left(usage, show));
    }
    Problem::parse(answer).map(Told::Problem)
}

/// How far east of Greenwich this computer's clock is: asked once, off
/// the thread that draws, before the first reading is kept.
static OFFSET: OnceLock<i64> = OnceLock::new();

pub fn learn_offset() {
    OFFSET.get_or_init(crate::usage::offset);
}

pub fn offset() -> i64 {
    OFFSET.get().copied().unwrap_or_default()
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub use super::marks::Tone;

/// Whether little is left of a window: under a quarter.
fn low(window: &crate::usage::Window) -> bool {
    (100.0 - window.used).floor() < 25.0
}

/// A window of a plan in words, the same in every place: its scope and
/// kind, what is left, and where `resets`, when it starts anew:
/// `Week 24% left · resets Sat 00:00`, `5 hours 97% left`.
fn words_of(window: &crate::usage::Window, resets: bool, now: u64, offset: i64) -> (String, Tone) {
    let kind = match window.kind {
        Kind::FiveHours => "5 hours",
        Kind::Week => "week",
        Kind::Month => "month",
        Kind::Other => "limit",
    };
    let name = match window.scope.as_str() {
        "" => format!("{}{}", kind[..1].to_uppercase(), &kind[1..]),
        scope => format!("{scope} {kind}"),
    };
    let when = window.resets.filter(|_| resets).map(|at| format!(" · resets {}", crate::usage::when(at, now, offset))).unwrap_or_default();
    match left_of(window) {
        (_, Tone::Error) => (format!("{name} used up{when}"), Tone::Error),
        (left, tone) => (format!("{name} {left}% left{when}"), tone),
    }
}

/// What is left of a window, in whole percent, and the tone it is said
/// in, wherever it is said: plain, the warning colour under a quarter, and
/// the error colour where nothing is.
pub fn left_of(window: &crate::usage::Window) -> (f32, Tone) {
    if window.used >= 100.0 {
        return (0.0, Tone::Error);
    }
    ((100.0 - window.used).floor(), if low(window) { Tone::Warning } else { Tone::Plain })
}

/// The window of a plan a profile's row shows: the one its computer says
/// to show beside a start of it.
pub fn shown_window(told: &Told) -> Option<&crate::usage::Window> {
    match told {
        Told::Left(usage, show) => usage.windows.get((*show)?),
        Told::Problem(_) => None,
    }
}

/// Every window of a plan in words, each in its own tone, the one shown
/// first. A window with little left says when it starts anew right after
/// it; where every one that says so starts anew at the same moment, and
/// they stand together, it is said once, after the last of them:
/// `Fable week 14% left · Week 24% left · resets Sat 00:00`.
pub fn reading(usage: &Usage, show: Option<usize>, now: u64, offset: i64) -> Vec<(String, Tone)> {
    reading_as(usage, show, now, offset, low)
}

/// The same, saying when a window starts anew wherever `resets` says.
fn reading_as(usage: &Usage, show: Option<usize>, now: u64, offset: i64, resets: fn(&crate::usage::Window) -> bool) -> Vec<(String, Tone)> {
    let first = show.and_then(|at| usage.windows.get(at));
    let rest = usage.windows.iter().enumerate().filter(|(at, _)| Some(*at) != show.filter(|_| first.is_some())).map(|(_, window)| window);
    let order: Vec<_> = first.into_iter().chain(rest).collect();
    let resetting: Vec<usize> = (0..order.len()).filter(|&at| resets(order[at]) && order[at].resets.is_some()).collect();
    let once = resetting.len() > 1 && resetting.windows(2).all(|pair| pair[1] == pair[0] + 1 && order[pair[1]].resets == order[pair[0]].resets);
    let mut parts = Vec::new();
    for (at, window) in order.iter().enumerate() {
        parts.push(words_of(window, !once && resets(window), now, offset));
        if let Some(when) = window.resets.filter(|_| once && resetting.last() == Some(&at)) {
            let tone = if resetting.iter().any(|&at| order[at].used >= 100.0) { Tone::Error } else { Tone::Warning };
            parts.push((format!("resets {}", crate::usage::when(when, now, offset)), tone));
        }
    }
    parts
}

/// The ink of a tone, in the card's own colours.
pub fn ink(tone: Tone, theme: &Theme) -> Rgb {
    let c = &theme.chrome;
    match tone {
        Tone::Plain => c.secondary,
        Tone::Warning => theme.status_label("blocked"),
        Tone::Error => theme.status_label("error"),
    }
}

/// What the options' head says of a profile's plan: its windows, or
/// `signed out`.
pub fn head_parts(told: &Told, now: u64, offset: i64) -> Vec<(String, Tone)> {
    match told {
        Told::Problem(Problem::SignedOut) => vec![("signed out".into(), Tone::Plain)],
        Told::Problem(_) => Vec::new(),
        Told::Left(usage, show) => reading(usage, *show, now, offset),
    }
}

/// Every window of a plan in words, the shown one first, each saying when
/// it starts anew, however much is left: what a chip of the bar at the
/// bottom tells under the pointer.
pub fn tip_words(told: &Told, now: u64, offset: i64) -> String {
    match told {
        Told::Left(usage, show) => reading_as(usage, *show, now, offset, |_| true).into_iter().map(|(words, _)| words).collect::<Vec<_>>().join(" · "),
        told => head_words(told, now, offset),
    }
}

/// The same as words alone.
pub fn head_words(told: &Told, now: u64, offset: i64) -> String {
    head_parts(told, now, offset).into_iter().map(|(words, _)| words).collect::<Vec<_>>().join(" · ")
}

/// The words a start of `profile` sends its computer: a chat or the
/// agent's own program, and the model and effort chosen where they are not
/// the profile's (both, or the model alone where it takes no effort). A
/// model of none where the profile names one is the agent's default, said
/// as `--model ""`: its computer forgets the profile's once the Terminal
/// is there, and never before. Nothing in the window adds arguments of a
/// start's own: a profile starts with its own. A start of 0.25's CLI or
/// phones that names some still goes, through the Core.
pub fn start_words(profile: &Profile, chat: bool, model: &str, effort: &str) -> Vec<String> {
    // A chat is named by the agent's chat name: `chat:antigravity@x`.
    let slug = profile.id.find('@').map_or("", |at| &profile.id[at..]);
    let mut argv = vec![if chat { format!("chat:{}{slug}", profile.agent.chat_name()) } else { format!("agent:{}", profile.id) }];
    if model.is_empty() && !profile.model.is_empty() {
        argv.extend(["--model".to_owned(), String::new()]);
        // The agent's own model at an effort: a Terminal's alone.
        if !effort.is_empty() && !chat {
            argv.extend(["--effort".to_owned(), effort.to_owned()]);
        }
    } else if !model.is_empty() && (model != profile.model || effort != profile.effort) {
        argv.extend(["--model".to_owned(), model.to_owned()]);
        if !effort.is_empty() {
            argv.extend(["--effort".to_owned(), effort.to_owned()]);
        }
    }
    argv
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::Window;

    fn profile(id: &str, title: &str, model: &str, effort: &str) -> Profile {
        let (agent, name) = id.split_once('@').map_or((id, ""), |(agent, _)| (agent, title.rsplit(" · ").next().unwrap()));
        Profile { id: id.into(), agent: Agent::offered(agent).unwrap(), title: title.into(), name: name.into(), arguments: String::new(), home: String::new(), model: model.into(), effort: effort.into(), environment: vec![], program: String::new(), sign_in: String::new(), usage_of: String::new() }
    }

    #[test]
    fn a_computers_profiles_are_read_from_its_answer_and_one_that_is_not_whole_is_left_out() {
        let body = r#"{"version":1,"profiles":[{"id":"claude","agent":"claude","title":"Claude Code","name":"","program":"~/bin/claude-next","home":"","arguments":"--chrome","environment":["HTTPS_PROXY","NOTE"],"model":"claude-fable-5-2","effort":"high","signIn":"claude","usageOf":"claude"},{"id":"agy@x","agent":"agy","title":"Antigravity · X","name":"X","model":"flash","effort":"low"},{"id":"nobody","agent":"nobody","title":"Nobody"},{"id":"codex","title":"Codex"},{"id":"bad","agent":"codex","title":"Bad\u001b[2J"}],"profileProblems":[]}"#;
        let told = profiles(&crate::json::parse(body).unwrap()).unwrap();
        assert_eq!(told.len(), 2);
        assert_eq!(told[0], Profile { id: "claude".into(), agent: Agent::Claude, title: "Claude Code".into(), name: String::new(), arguments: "--chrome".into(), home: String::new(), model: "claude-fable-5-2".into(), effort: "high".into(), environment: vec!["HTTPS_PROXY".into(), "NOTE".into()], program: "~/bin/claude-next".into(), sign_in: "claude".into(), usage_of: "claude".into() });
        assert_eq!((told[1].agent, told[1].name.as_str(), told[1].model.as_str()), (Agent::Antigravity, "X", "flash"));
        // A computer of before profiles says nothing of them; one with none
        // installed says so.
        assert_eq!(profiles(&crate::json::parse(r#"{"version":1,"workspaces":[]}"#).unwrap()), None);
        assert_eq!(profiles(&crate::json::parse(r#"{"profiles":[]}"#).unwrap()), Some(vec![]));
    }

    #[test]
    fn a_start_opens_on_the_profile_its_project_was_last_started_with_else_the_computers_while_it_is_there() {
        let profiles = [profile("claude", "Claude Code", "", ""), profile("claude@work", "Claude Code · Work", "", ""), profile("codex", "Codex", "", "")];
        let body = r#"{"version":1,"workspaces":[{"id":"a","root":"/orbit","folder":"/orbit","lastStart":{"profile":"claude@work","place":"branch"}},{"id":"b","root":"/orbit","folder":"/orbit/.w/b"},{"id":"c","root":"/moon","folder":"/moon","lastStart":{"profile":""}},{"id":"d","root":"/gone","folder":"/gone","lastStart":{"profile":"claude@old"}},{"id":"e","root":"/new","folder":"/new","lastStart":{"place":"folder"}}],"profiles":[],"lastStart":{"profile":"codex"}}"#;
        let last = LastStart::read(&crate::json::parse(body).unwrap()).unwrap();
        assert_eq!(last.profile("/orbit", &profiles), Some("claude@work"));
        // As said, for the page, which opens a Terminal only on one again;
        // and where each project's last new workspace went.
        assert_eq!((last.of_project("/moon"), last.of_project("/new")), (Some(""), None));
        assert_eq!(["/orbit", "/moon", "/new"].map(|root| last.in_folder(root)), [Some(false), None, Some(true)]);
        // A Terminal only, a profile no longer there, a project started
        // only by its place and one never started: the computer's.
        for root in ["/moon", "/gone", "/new", "/elsewhere"] {
            assert_eq!(last.profile(root, &profiles), Some("codex"), "{root}");
        }
        assert_eq!(last.profile("/gone", &profiles[..2]), None);
        // Nothing started there yet; and a computer of before 0.27.
        let none = LastStart::read(&crate::json::parse(r#"{"version":1,"workspaces":[],"lastStart":{}}"#).unwrap()).unwrap();
        assert_eq!((none.computer.as_deref(), none.profile("/orbit", &profiles)), (None, None));
        assert_eq!(LastStart::read(&crate::json::parse(r#"{"version":1,"workspaces":[]}"#).unwrap()), None);
    }

    fn usage(windows: &[(Kind, &str, f32, Option<u64>)]) -> Usage {
        Usage { plan: "Max".into(), windows: windows.iter().map(|&(kind, scope, used, resets)| Window { kind, scope: scope.into(), used, resets, binds: false }).collect() }
    }

    #[test]
    fn every_window_of_a_plan_is_named_the_one_shown_first() {
        // Thursday 2026-12-17 12:00 UTC, in a zone three hours east.
        let (now, east) = (1_797_508_800, 3 * 3600);
        let friday = now + 30 * 3600;
        let week = usage(&[(Kind::Week, "", 76., Some(friday)), (Kind::Week, "Fable", 86., Some(friday)), (Kind::FiveHours, "", 3., None)]);
        // Every window in the same words, the one shown first; when those
        // with little left start anew together is said once.
        assert_eq!(head_words(&Told::Left(week.clone(), Some(1)), now, east), "Fable week 14% left · Week 24% left · resets Fri 21:00 · 5 hours 97% left");
        assert_eq!(head_words(&Told::Left(week, Some(2)), now, east), "5 hours 97% left · Week 24% left · Fable week 14% left · resets Fri 21:00");
        let up = usage(&[(Kind::Month, "GPT-6", 100., None), (Kind::Other, "", 10., None)]);
        assert_eq!(head_words(&Told::Left(up, None), now, east), "GPT-6 month used up · Limit 90% left");
    }

    #[test]
    fn each_window_reads_in_its_own_tone_and_says_when_it_starts_anew_after_itself_or_once_for_all() {
        // Thursday 2026-12-17 12:00 UTC, in a zone three hours east.
        let (now, east) = (1_797_508_800, 3 * 3600);
        let (friday, evening) = (now + 30 * 3600, now + 6 * 3600);
        let read = |windows: &[(Kind, &str, f32, Option<u64>)]| reading(&usage(windows), None, now, east);
        let part = |words: &str, tone| (words.to_owned(), tone);
        // None low: nothing says when it starts anew.
        assert_eq!(read(&[(Kind::Week, "", 40., Some(friday)), (Kind::FiveHours, "", 3., Some(evening))]), [part("Week 60% left", Tone::Plain), part("5 hours 97% left", Tone::Plain)]);
        // One low: it says so right after itself, in its tone.
        assert_eq!(read(&[(Kind::Week, "", 40., Some(friday)), (Kind::Week, "Fable", 86., Some(friday))]), [part("Week 60% left", Tone::Plain), part("Fable week 14% left · resets Fri 21:00", Tone::Warning)]);
        // Two low that start anew at the same moment: once, after both.
        assert_eq!(
            read(&[(Kind::Week, "", 76., Some(friday)), (Kind::Week, "Fable", 86., Some(friday)), (Kind::FiveHours, "", 3., None)]),
            [part("Week 24% left", Tone::Warning), part("Fable week 14% left", Tone::Warning), part("resets Fri 21:00", Tone::Warning), part("5 hours 97% left", Tone::Plain)]
        );
        // Two low that start anew at different moments: each after itself.
        assert_eq!(
            read(&[(Kind::FiveHours, "", 90., Some(evening)), (Kind::Week, "", 100., Some(friday))]),
            [part("5 hours 10% left · resets 21:00", Tone::Warning), part("Week used up · resets Fri 21:00", Tone::Error)]
        );
        // The same moment, but a window with more left between them: each.
        assert_eq!(
            read(&[(Kind::Week, "", 76., Some(friday)), (Kind::FiveHours, "", 3., Some(evening)), (Kind::Week, "Fable", 100., Some(friday))]),
            [part("Week 24% left · resets Fri 21:00", Tone::Warning), part("5 hours 97% left", Tone::Plain), part("Fable week used up · resets Fri 21:00", Tone::Error)]
        );
        let up = read(&[(Kind::Week, "", 100., Some(friday)), (Kind::Week, "Fable", 90., Some(friday))]);
        assert_eq!(up.last(), Some(&part("resets Fri 21:00", Tone::Error)));
    }

    #[test]
    fn an_answer_about_a_plan_is_read_with_the_window_to_show() {
        let answer = r#"{"read":1797508800,"plan":"Max","windows":[{"kind":"week","scope":"","used":76,"resets":1797627600,"binds":true},{"kind":"week","scope":"Fable","used":86,"resets":1797627600,"binds":false}],"show":1}"#;
        let Some(Told::Left(usage, show)) = told(answer) else { panic!("{answer}") };
        assert_eq!((usage.windows.len(), show), (2, Some(1)));
        // A window that is not there is none to show.
        assert!(matches!(told(&answer.replace(r#""show":1"#, r#""show":7"#)), Some(Told::Left(_, None))));
        assert_eq!(told(r#"{"read":1,"problem":"signed out"}"#), Some(Told::Problem(Problem::SignedOut)));
        assert_eq!(told("This Moonship does not know that."), None);
    }

    #[test]
    fn a_start_says_the_model_and_effort_only_where_they_are_not_the_profiles() {
        let [own, work] = [profile("claude", "Claude Code", "claude-fable-5-2", "high"), profile("claude@work", "Claude Code · Work", "", "")];
        assert_eq!(start_words(&own, true, "claude-fable-5-2", "high"), ["chat:claude"]);
        // Default where the profile names a model: the start says so.
        assert_eq!(start_words(&own, false, "", ""), ["agent:claude", "--model", ""]);
        assert_eq!(start_words(&own, false, "", "low"), ["agent:claude", "--model", "", "--effort", "low"]);
        assert_eq!(start_words(&own, true, "", "low"), ["chat:claude", "--model", ""]);
        assert_eq!(start_words(&work, false, "", ""), ["agent:claude@work"]);
        // A chat is named by the agent's chat name, a profile's name after it.
        let [agy, fast] = [profile("agy", "Antigravity", "", ""), profile("agy@fast", "Antigravity · Fast", "", "")];
        assert_eq!(start_words(&agy, true, "flash", "low"), ["chat:antigravity", "--model", "flash", "--effort", "low"]);
        assert_eq!(start_words(&fast, true, "", ""), ["chat:antigravity@fast"]);
        assert_eq!(start_words(&fast, false, "", ""), ["agent:agy@fast"]);
        assert_eq!(start_words(&own, false, "claude-fable-5-2", "high"), ["agent:claude"]);
        assert_eq!(start_words(&own, false, "claude-fable-5-2", "low"), ["agent:claude", "--model", "claude-fable-5-2", "--effort", "low"]);
        // An effort of none is the model alone.
        assert_eq!(start_words(&own, false, "claude-fable-5-2", ""), ["agent:claude", "--model", "claude-fable-5-2"]);
        assert_eq!(start_words(&work, false, "claude-haiku-5-5", "high"), ["agent:claude@work", "--model", "claude-haiku-5-5", "--effort", "high"]);
    }
}
