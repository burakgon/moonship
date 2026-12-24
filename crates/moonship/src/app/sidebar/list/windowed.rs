//! What the list says of a workspace or a project that is in another window
//! than the list's: of a project where its branch stands, of a workspace in
//! its second line, or after its name where it has none. No row gets taller
//! for it, so nothing in the list moves as a window opens or closes.
use super::*;

pub(super) const OWN: &str = "In its own window";
/// In the list of its project's window, which it was taken out of.
const MAIN: &str = "In the main window";
pub(super) const TEXTS: [(Style, &str); 2] = [(Style::Note, OWN), (Style::Note, MAIN)];
/// The least a name keeps beside them.
const NAMED: f64 = 60.;

impl Entry {
    /// What the row of a task says of its window. What its agent says gives
    /// way to that, but never where the person is needed.
    pub(super) fn tells_window(&self) -> Option<&'static str> {
        self.elsewhere.filter(|_| !self.says() || self.state < State::PlanNeedsYou)
    }

    /// What the pointer resting on its row says, or on the heading of its
    /// project: its name, its branch or whose it is, its folder, and which
    /// other window it is in.
    pub(in crate::app::sidebar) fn tip(&self, heading: bool) -> String {
        let name = if heading { self.heading() } else { self.name.as_str() };
        let aside = if self.temp { "Temp project" } else { self.aside.as_str() };
        let window = if heading { self.project_windowed.then_some(OWN) } else { self.elsewhere };
        let said = [name, aside, &self.folder, window.unwrap_or_default()];
        said.into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

impl Bar {
    /// Which other window a workspace is in, as its row says it. Of one that
    /// is in its project's the heading says so.
    pub(super) fn elsewhere(&self, workspace: &str) -> Option<&'static str> {
        let there = self.window_of(workspace);
        match there {
            _ if *there == self.holds => None,
            Holds::Workspace(_) => Some(OWN),
            Holds::Everything => Some(MAIN),
            Holds::Project(_) => None,
        }
    }

    /// Whether a project has a window of its own that is not this one.
    pub(super) fn project_windowed(&self, root: &str) -> bool {
        let there = self.window_of_project(root);
        *there != Holds::Everything && *there != self.holds
    }

    /// How much of `room` a name keeps with the words right after it, which
    /// follow on where it is cut. The buttons under the pointer took `taken`
    /// of that room: the words give way to them, and the name stays as it
    /// is.
    pub(super) fn beside_words(&self, words: &str, name: (Style, &str, usize), room: i32, taken: i32) -> i32 {
        let words = self.wide(Style::Note, words) + 1 + self.px(6.);
        let left = (room + taken - words).max(self.px(NAMED)).min(room);
        match name {
            // What it shares with another project's is cut out of its middle.
            (style, name, 0) if self.wide(style, name) > left => left.min((style.wide_in(name, f64::from(left) / self.scale) * self.scale).ceil() as i32 + 1),
            _ => left,
        }
    }

    /// For a test: the rows and headings of what is in another window, each
    /// with what it says in that place.
    pub(super) fn describe_windowed(&self, out: &mut String) {
        for place in &self.list.places {
            let Some((group, entry)) = self.list.entry(place.kind) else { continue };
            let (name, says) = match place.kind {
                Kind::Project(..) if entry.project_windowed => (&entry.project, OWN),
                Kind::Temp(..) if let Some(words) = entry.elsewhere => (&entry.name, words),
                Kind::Entry(..) if entry.elsewhere.is_some() => (&entry.name, entry.tells_window().unwrap_or(&entry.line)),
                _ => continue,
            };
            let _ = writeln!(out, "own-window {}.{} {} {says}", group.name, name.replace(char::is_whitespace, "_"), place.rect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent, listing, middle};
    use super::*;
    use crate::app::renderer::Mark;

    const LONG: &str = "Let the login wait for the second step on every page of the shop";
    const WORD: &str = "payments-and-invoices-for-the-shops-of-the-harbours";

    fn own(name: &str) -> Holds {
        Holds::Workspace(format!("id-{name}"))
    }

    fn project(name: &str) -> Holds {
        Holds::Project(format!("/code/{name}"))
    }

    fn see(bar: &mut Bar) {
        bar.lay_out((1280, 1200), 1.);
        bar.groups_changed("local", vec![Group::local()]);
    }

    /// Atlas, whose agent is in front. Orbit with an agent in its folder and
    /// a task of every kind: at work, asking, waiting for its plan, failed,
    /// with an agent that said nothing yet, with none, and with two. Lumen,
    /// of which the list has a task alone. A temp project.
    fn every_kind() -> Bar {
        let mut bar = listing(&[
            ("atlas", "", "atlas", "main", &[7]),
            ("orbit", "", "orbit", "main", &[1]),
            ("orbit", "/ws/work", "work", "ms/work", &[2]),
            ("orbit", "/ws/asks", "asks", "ms/asks", &[3]),
            ("orbit", "/ws/failed", "failed", "ms/failed", &[4]),
            ("orbit", "/ws/silent", "silent", "ms/silent", &[5]),
            ("orbit", "/ws/empty", "empty", "ms/empty", &[]),
            ("orbit", "/ws/two", "two", "ms/two", &[8, 9]),
            ("lumen", "/ws/lone", "lone", "ms/lone", &[]),
            ("notes", "/home/notes", "notes", "", &[6]),
        ]);
        for (id, status, says) in [(7, "idle", "Looks right"), (1, "idle", "Done so far"), (2, "working", "Runs the tests"), (3, "blocked", "Allow edit?"), (4, "error", "No such model"), (8, "working", "Reads"), (9, "idle", "")] {
            agent(&mut bar, id, status, says);
        }
        bar.facts.insert(5, Facts { id: 5, program: "codex".into(), ..Facts::default() });
        bar.projects.workspaces.last_mut().unwrap().temp = true;
        bar.projects.index();
        bar.sidebar.focus = Some(7);
        bar.focus = Some(7);
        see(&mut bar);
        bar
    }

    /// Where everything in the list stands.
    fn places(bar: &Bar) -> Vec<(Rect, Kind)> {
        bar.list.places.iter().map(|place| (place.rect, place.kind)).collect()
    }

    /// The words drawn in the list, each with where it starts, its line, its
    /// style and its ink.
    fn words(bar: &Bar) -> Vec<(String, i32, i32, Style, Rgb)> {
        let theme = Theme::named("dark").unwrap();
        let mut marks = vec![];
        bar.list_marks(&theme, &mut marks);
        let word = |mark| match mark {
            Mark::Label { text, style, x, y, color, .. } => Some((text.into_owned(), x, y, style, color)),
            _ => None,
        };
        marks.into_iter().filter_map(word).collect()
    }

    /// What tests are told that a row or a heading says of its window.
    fn told(bar: &Bar, name: &str) -> Option<String> {
        let scene = bar.describe();
        let line = scene.lines().find(|line| line.starts_with(&format!("own-window local.{name} ")))?;
        Some(line.splitn(7, ' ').nth(6)?.to_owned())
    }

    fn tip(bar: &Bar, what: &str) -> String {
        let (x, y) = middle(bar, what).unwrap();
        bar.list_tip(x, y).unwrap().into_owned()
    }

    #[test]
    fn nothing_in_the_list_moves_as_a_window_of_its_own_opens_or_closes() {
        let mut bar = every_kind();
        let (stood, said) = (places(&bar), words(&bar));
        let tertiary = Theme::named("dark").unwrap().chrome.tertiary;
        // What a row said, and whether that gives way: at the same place, in
        // the ink and the style of a branch. A row of one line has the words
        // after its name, and one that needs the person keeps what it says.
        let kinds = [
            (own("work"), Some("Runs the tests"), true),
            (own("notes"), Some("/home/notes"), true),
            (own("asks"), Some("Allow edit?"), false),
            (own("failed"), Some("No such model"), false),
            (own("silent"), None, true),
            (own("empty"), None, true),
            (own("two"), None, true),
            (project("orbit"), Some("main"), true),
            (project("lumen"), None, true),
        ];
        for (holds, line, gives_way) in kinds {
            assert!(bar.tell_windows(vec![holds.clone()]));
            assert_eq!(places(&bar), stood, "{holds:?}");
            let now = words(&bar);
            let gone: Vec<_> = said.iter().filter(|word| !now.contains(word)).collect();
            let new: Vec<_> = now.iter().filter(|word| !said.contains(word)).collect();
            match (&gone[..], &new[..]) {
                ([], []) => assert!(!gives_way, "{holds:?}"),
                ([], [(words, .., Style::Note, ink)]) => assert_eq!((words.as_str(), *ink, line), (OWN, tertiary, None), "{holds:?}"),
                ([(before, x, y, ..)], [(words, now_x, now_y, Style::Note, ink)]) => {
                    assert_eq!((Some(before.as_str()), words.as_str(), *ink), (line, OWN, tertiary), "{holds:?}");
                    assert_eq!((now_x, now_y, gives_way), (x, y, true), "{holds:?}");
                }
                other => panic!("{holds:?}: {other:?}"),
            }
            // It closes, and all is as it was.
            assert!(bar.tell_windows(vec![]));
            assert_eq!((places(&bar), words(&bar)), (stood.clone(), said.clone()), "{holds:?}");
        }
    }

    #[test]
    fn a_question_is_never_covered_and_the_tip_tells_of_the_window_all_the_same() {
        let mut bar = every_kind();
        assert_eq!((told(&bar, "asks"), tip(&bar, "workspace local.asks")), (None, "asks · orbit · /ws/asks".into()));
        bar.tell_windows(["work", "asks", "failed", "notes"].map(own).into_iter().chain([project("lumen")]).collect::<Vec<_>>());
        assert_eq!(told(&bar, "work").as_deref(), Some("In its own window"));
        assert_eq!(told(&bar, "asks").as_deref(), Some("Allow edit?"));
        assert_eq!(told(&bar, "failed").as_deref(), Some("No such model"));
        assert_eq!((told(&bar, "lumen").as_deref(), told(&bar, "lone"), told(&bar, "orbit")), (Some(OWN), None, None));
        assert_eq!(tip(&bar, "workspace local.asks"), "asks · orbit · /ws/asks · In its own window");
        assert_eq!(tip(&bar, "temp local.notes"), "notes · Temp project · /home/notes · In its own window");
        assert_eq!(tip(&bar, "project local.lumen"), "lumen · lumen · /ws/lone · In its own window");
        assert_eq!(tip(&bar, "workspace local.orbit"), "orbit · main · /code/orbit");
        // One that is answered, and goes on, says it again.
        agent(&mut bar, 3, "working", "Edits");
        see(&mut bar);
        assert_eq!(told(&bar, "asks").as_deref(), Some(OWN));
        // One on its way out says that alone.
        bar.leaving.insert("id-work".into());
        see(&mut bar);
        assert_eq!(told(&bar, "work"), None);
        assert!(words(&bar).iter().any(|(word, ..)| word == "Deleting…"));
    }

    #[test]
    fn a_long_name_gives_way_to_the_words_and_they_to_the_buttons_under_the_pointer() {
        let mut bar = listing(&[("atlas", "", "atlas", "main", &[7]), (LONG, "", LONG, "main", &[1]), (LONG, "/ws/long", "long", "ms/long", &[]), (WORD, "", WORD, "main", &[2])]);
        agent(&mut bar, 7, "idle", "Looks right");
        bar.projects.workspaces[2].name = LONG.into();
        bar.facts.insert(1, Facts { id: 1, program: "zsh".into(), ..Facts::default() });
        bar.sidebar.focus = Some(7);
        bar.focus = Some(7);
        // The room of the words that begin so: of two headings and the row
        // between them.
        let names = ["Let the", "payments"];
        let rooms = |bar: &Bar, begins: &[&str]| {
            let theme = Theme::named("dark").unwrap();
            let mut marks = vec![];
            bar.list_marks(&theme, &mut marks);
            let room = |mark: &Mark| match mark {
                Mark::Label { text, width, .. } if begins.iter().any(|begins| text.starts_with(begins)) => Some(i32::from(*width)),
                _ => None,
            };
            marks.iter().filter_map(room).collect::<Vec<_>>()
        };
        for width in [284., 240.] {
            bar.tell_windows(vec![]);
            bar.set_width(width);
            see(&mut bar);
            let alone = rooms(&bar, &names);
            bar.tell_windows(vec![project(LONG), own("long"), project(WORD)]);
            let (cut, words) = (rooms(&bar, &names), rooms(&bar, &[OWN]));
            // The words are whole at rest, and the names have what is left:
            // a word or two at the least, and no room after those.
            let whole = bar.wide(Style::Note, OWN);
            assert_eq!((alone.len(), cut.len(), words.len()), (3, 3, 3));
            assert!(words.iter().zip(&cut).all(|(words, name)| *words >= whole || *name <= 60), "{words:?} of {whole} beside {cut:?} at {width}");
            assert!(cut.iter().zip(&alone).all(|(now, before)| now < before && *now >= 30), "{cut:?} {alone:?} at {width}");
            for ((style, name), now) in [(Style::Name, LONG), (Style::Tab, LONG), (Style::Name, WORD)].into_iter().zip(&cut) {
                let drawn = style.wide_in(name, f64::from(*now));
                assert!((f64::from(*now) - drawn).abs() < 2., "{now} for {drawn} at {width}");
            }
            // The buttons under the pointer take the room of the words, and
            // no name gets shorter or longer as it comes and goes.
            let pointed: [fn(&Kind) -> bool; 2] = [|kind| matches!(kind, Kind::Project(_, 1)), |kind| matches!(kind, Kind::Entry(..))];
            for (at, pointed) in pointed.into_iter().enumerate() {
                let r = bar.list.places.iter().find(|place| pointed(&place.kind)).unwrap().rect;
                bar.pointer = Some((f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2)));
                assert_eq!(rooms(&bar, &names), cut, "at {width}");
                let now = rooms(&bar, &[OWN]);
                let gave = now.iter().zip(&words).map(|(now, words)| now < words).collect::<Vec<_>>();
                assert!(now.len() < 3 || gave == [at == 0, at == 1, false], "{now:?} {words:?} at {width}");
                bar.pointer = None;
            }
        }
    }

    #[test]
    fn a_list_says_it_of_what_is_in_another_window_than_its_own() {
        let mut core = every_kind();
        core.focus = Some(2);
        let windows = [project("orbit"), own("work"), own("notes")];
        // In its project's window its row says so, in its own none does; and
        // the heading there tells of the project's.
        for (holds, says) in [(project("orbit"), [None, Some(OWN)]), (own("work"), [Some(OWN), None]), (own("notes"), [None, None])] {
            let mut bar = std::mem::replace(&mut core, every_kind()).holding(holds.clone());
            bar.tell_windows(windows.to_vec());
            bar.hide(false);
            see(&mut bar);
            assert_eq!([told(&bar, "orbit").as_deref(), told(&bar, "work").as_deref()], says, "{holds:?}");
            assert_eq!(told(&bar, "notes"), None, "{holds:?}");
        }
    }

    #[test]
    fn a_projects_list_says_of_what_the_main_window_has_that_it_is_there() {
        let mut bar = every_kind().holding(project("orbit"));
        bar.focus = Some(2);
        bar.hide(false);
        see(&mut bar);
        let (stood, said) = (places(&bar), words(&bar));
        assert_eq!(told(&bar, "work"), None);
        // In the place and the ink that the main window's list has for one
        // in a window of its own, and none for a question.
        let back = ["work", "empty", "asks"].map(own).into_iter().filter_map(|holds| if let Holds::Workspace(id) = holds { Some(id) } else { None });
        bar.tell_windows(Open { windows: vec![project("orbit")], back: back.collect() });
        see(&mut bar);
        assert_eq!(places(&bar), stood);
        assert_eq!((told(&bar, "work").as_deref(), told(&bar, "empty").as_deref(), told(&bar, "asks").as_deref()), (Some(MAIN), Some(MAIN), Some("Allow edit?")));
        assert_eq!((told(&bar, "orbit"), tip(&bar, "workspace local.asks")), (None, "asks · orbit · /ws/asks · In the main window".into()));
        let tertiary = Theme::named("dark").unwrap().chrome.tertiary;
        let ran = said.iter().find(|(word, ..)| word == "Runs the tests").unwrap();
        assert!(words(&bar).contains(&(MAIN.into(), ran.1, ran.2, Style::Note, tertiary)), "{:?}", words(&bar));
    }
}
