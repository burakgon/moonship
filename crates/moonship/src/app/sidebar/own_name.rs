//! The name of what a window of its own shows, first in its strip while its
//! list is put away: the tile of the project and the name of the workspace,
//! as the list has them. A press on it opens the menu its row has. The main
//! window has none: what it shows is lit in its list.
use super::list::{self, Entry, Heading};
use super::*;
use crate::app::projects::Workspace;
use std::fmt::Write as _;

/// The most a name takes.
const MOST: f64 = 160.;
/// Its tile, and the room before it, after it and after the name.
const TILE: f64 = 20.;
const BEFORE: f64 = 4.;
const BETWEEN: f64 = 6.;
const AFTER: f64 = 8.;
/// From there to the first tab.
pub(super) const GAP: f64 = 4.;

/// Whose menu a press on it opens.
#[derive(Debug, PartialEq, Eq)]
pub enum Shows {
    Row(Action),
    Heading(Heading),
}

impl Bar {
    /// Whether its list has all there is: what is about more than a project
    /// is in that one alone.
    pub fn whole(&self) -> bool {
        self.holds == Holds::Everything
    }

    /// The workspace this window is of, where it is one's own. With nothing
    /// open in it, that is what is in front.
    pub(super) fn held_workspace(&self) -> Option<&Workspace> {
        match &self.holds {
            Holds::Workspace(id) => self.projects.find(id),
            _ => None,
        }
    }

    /// The folder of that, or of the project this window is of: where what
    /// is opened goes while nothing in front says it. None of the main one.
    pub fn held_folder(&self) -> Option<&str> {
        match &self.holds {
            Holds::Everything => None,
            Holds::Project(root) => Some(root),
            Holds::Workspace(_) => self.held_workspace().map(|ws| ws.folder.as_str()).filter(|folder| !folder.is_empty()),
        }
    }

    /// What the system calls the window by before what is in front in it.
    pub fn window_name(&self) -> Option<&str> {
        let (entry, heading) = self.shown_entry()?;
        Some(if heading { entry.heading() } else { &entry.name })
    }

    /// The row of what it names: of the workspace in front, else in a
    /// project's window that of the project, which goes by its heading.
    fn own_name_entry(&self) -> Option<(&Entry, bool)> {
        self.shown_entry().filter(|_| !self.listed())
    }

    /// The same with its list beside it or away.
    fn shown_entry(&self) -> Option<(&Entry, bool)> {
        let of = match &self.holds {
            Holds::Everything => return None,
            Holds::Workspace(id) => Some(id.as_str()),
            Holds::Project(_) => self.workspace_in_front().map(|ws| ws.id.as_str()),
        };
        let rows = &self.list.groups.iter().find(|group| group.name == self.list.active)?.rows;
        match of {
            Some(id) => rows.iter().find(|entry| entry.workspace == id).map(|entry| (entry, false)),
            None => rows.first().map(|entry| (entry, true)),
        }
    }

    fn own_name_words(&self) -> Option<&str> {
        let (entry, heading) = self.own_name_entry()?;
        Some(if heading { entry.heading() } else { &entry.name })
    }

    pub(super) fn own_name_texts(&self) -> Option<(Style, String)> {
        Some((Style::Tab, self.own_name_words()?.to_owned()))
    }

    /// The room it takes of the strip with its words, and as its tile alone:
    /// each with the gap after it. A long name takes it up to where it is
    /// cut: the first tab stands as near to that as to a short one.
    pub(super) fn own_name_rooms(&self) -> Option<(i32, i32)> {
        let (tile, most) = (self.px(BEFORE + TILE + BEFORE + GAP), self.px(MOST));
        let ((entry, _), words) = (self.own_name_entry()?, self.own_name_words()?);
        let mut name = self.wide(Style::Tab, words).min(most);
        // What it shares with another project's is cut out of its middle.
        if name == most && entry.shared == 0 {
            name = ((Style::Tab.wide_in(words, MOST) * self.scale).ceil() as i32).min(most);
        }
        Some((self.px(BEFORE + TILE + BETWEEN) + name + 1 + self.px(AFTER + GAP), tile))
    }

    pub(super) fn own_name_marks(&self, r: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some((entry, _)) = self.own_name_entry() else { return };
        let over = crate::app::look::lit(r, self.pointer.is_some_and(|(x, y)| r.contains(x, y)));
        let mut p = Paint { marks, scale: self.scale };
        if over {
            p.fill(r, 8., theme.chrome.hover);
        }
        let side = p.px(TILE);
        let tile = Rect { x: r.x + p.px(BEFORE), y: r.y + (r.height - side) / 2, width: side, height: side };
        list::tile_marks(entry, tile, None, false, theme, &mut p);
        let x = tile.x + side + p.px(BETWEEN);
        let (words, room) = (self.own_name_words().unwrap_or_default(), r.x + r.width - p.px(AFTER) - x);
        if room > 0 {
            // One that is cut is so by all the room there may be: as it was
            // measured.
            let width = if self.wide(Style::Tab, words) > p.px(MOST) { p.px(MOST) } else { room };
            self.name_marks(words, entry.shared, Rect { x, width, ..r }, Style::Tab, theme.chrome.label, &mut p);
        }
    }

    /// What the pointer resting on it says: what it says on the row.
    pub(super) fn own_name_tip(&self, button: Button) -> Option<String> {
        let (entry, heading) = self.own_name_entry().filter(|_| button == Button::OwnName)?;
        Some(entry.tip(heading))
    }

    /// Where the name of a workspace is written while it is changed, with
    /// room for a longer one.
    pub(super) fn own_name_field(&self, id: &str) -> Option<Rect> {
        let r = self.place_of(Button::OwnName).filter(|_| self.own_name_entry().is_some_and(|(entry, _)| entry.workspace == id))?;
        let strip = self.strip();
        let x = r.x + self.px(BEFORE + TILE + BETWEEN - 5.);
        let width = (r.x + r.width - x).max(self.px(150.)).min(strip.x + strip.width - self.px(8.) - x);
        Some(Rect { x, y: r.y + self.px(2.), width, height: r.height - self.px(4.) })
    }

    pub fn own_name(&self) -> Option<Shows> {
        let (entry, heading) = self.own_name_entry()?;
        let computer = self.list.active.clone();
        Some(if heading {
            Shows::Heading(Heading { computer, root: entry.root.clone(), name: entry.heading().to_owned(), own: entry.own.then(|| entry.workspace.clone()) })
        } else {
            Shows::Row(Action::Open { computer, workspace: entry.workspace.clone(), terminal: None })
        })
    }

    pub(super) fn describe_own_name(&self, out: &mut String) {
        if let (Some(r), Some(words)) = (self.place_of(Button::OwnName), self.own_name_words()) {
            let _ = writeln!(out, "own-name strip {r} {words}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{glyphs, middle, place};
    use super::*;

    const FIX: &str = "Fix the login";
    const LONG: &str = "Let the login wait for the second step on every page of it";

    /// Orbit's own folder with Terminals 1 and 2, a workspace of it made for
    /// a task with 3 and 4, and a temp project with 5, in a window that holds
    /// `holds`, with its list put away.
    fn window(holds: Holds, name: &str, width: usize) -> Bar {
        let mut bar = Bar::new(Shared::default()).holding(holds);
        for (id, folder, called, terminals) in [("orbit", "/code/orbit", "orbit", [1, 2].as_slice()), ("fix", "/w/fix", name, &[3, 4]), ("notes", "/home/notes", "notes", &[5])] {
            bar.sidebar.rows.extend(terminals.iter().map(|&id| Node::Terminal(id)));
            let temp = id == "notes";
            bar.projects.workspaces.push(Workspace {
                id: id.into(),
                added: bar.projects.workspaces.len(),
                root: if temp { folder } else { "/code/orbit" }.into(),
                project: if temp { called } else { "orbit" }.into(),
                shared_prefix: 0,
                folder: folder.into(),
                name: called.into(),
                branch: if temp { String::new() } else { format!("ms/{id}") },
                git: !temp,
                repositories: vec![],
                own: true,
                deletable: false,
                terminals: terminals.to_vec(),
                setup: None,
                temp,
                keep_in: None,
                checkout: None,
                named: false,
            });
        }
        bar.projects.index();
        bar.projects.ready = true;
        bar.hide(true);
        see(&mut bar, width);
        bar
    }

    fn see(bar: &mut Bar, width: usize) {
        bar.lay_out((width, 800), 1.);
        bar.groups_changed("local", vec![list::Group::local()]);
        bar.measure(&mut glyphs(1.));
    }

    fn fix() -> Holds {
        Holds::Workspace("fix".into())
    }

    fn says(bar: &Bar) -> Option<String> {
        let scene = bar.describe();
        let line = scene.lines().find(|line| line.starts_with("own-name strip "))?;
        Some(line.splitn(7, ' ').nth(6)?.to_owned())
    }

    #[test]
    fn a_window_of_its_own_says_what_it_shows_while_its_list_is_away() {
        let mut bar = window(fix(), FIX, 1200);
        bar.look_at(3);
        assert_eq!(says(&bar).as_deref(), Some(FIX));
        // After the button that shows the list, and the first tab after it.
        let (toggle, name, tab) = (place(&bar, "button sidebar").unwrap(), place(&bar, "button window-name").unwrap(), place(&bar, "tab 3").unwrap());
        assert_eq!((name.x, name.y, name.height), (toggle.x + 28 + 6, toggle.y, 28));
        assert_eq!(tab.x, name.x + name.width + 4);
        // It rests there and is lit under the pointer, and says what the
        // row says.
        let (x, y) = middle(name);
        assert_eq!(bar.button_at(x, y), Some(Button::OwnName));
        assert!(bar.point_at(Some((x, y))));
        assert_eq!(bar.tip().as_deref(), Some("Fix the login · orbit · /w/fix"));
        assert!(!bar.moves_window(x, y));
        assert_eq!(bar.own_name(), Some(Shows::Row(Action::Open { computer: "local".into(), workspace: "fix".into(), terminal: None })));
        // With the list beside the card, that says it.
        bar.hide(false);
        see(&mut bar, 1200);
        assert_eq!((says(&bar), bar.own_name()), (None, None));
        // The main window has none.
        let mut main = window(Holds::Everything, FIX, 1200);
        main.look_at(3);
        assert_eq!(says(&main), None);
        assert_eq!(place(&main, "tab 3").unwrap().x, toggle.x + 28 + 6);
    }

    #[test]
    fn a_projects_window_names_the_workspace_in_front_and_the_project_where_there_is_none() {
        let mut bar = window(Holds::Project("/code/orbit".into()), FIX, 1200);
        bar.look_at(1);
        assert_eq!(says(&bar).as_deref(), Some("orbit"));
        assert_eq!(bar.own_name(), Some(Shows::Row(Action::Open { computer: "local".into(), workspace: "orbit".into(), terminal: None })));
        bar.look_at(3);
        assert_eq!(says(&bar).as_deref(), Some(FIX));
        bar.sidebar.rows.clear();
        bar.focus = None;
        bar.sidebar.focus = None;
        for ws in &mut bar.projects.workspaces {
            ws.terminals.clear();
        }
        bar.projects.index();
        see(&mut bar, 1200);
        assert_eq!(says(&bar).as_deref(), Some("orbit"));
        assert!(matches!(bar.own_name(), Some(Shows::Heading(Heading { root, name, .. })) if root == "/code/orbit" && name == "orbit"));
        // A temp project says it is one at the strip's end, not its name
        // again.
        let mut temp = window(Holds::Workspace("notes".into()), FIX, 1200);
        temp.look_at(5);
        assert_eq!(says(&temp).as_deref(), Some("notes"));
        assert!(temp.describe().lines().any(|line| line.starts_with("temp-note strip ") && line.ends_with(" Temp · not saved") && !line.contains("notes")), "{}", temp.describe());
    }

    #[test]
    fn a_projects_own_list_has_the_project_and_nothing_about_more_than_it() {
        let everything = ["button list-filter ", "button bell ", "button settings ", "button computers ", "button notice ", "computer ", "computer-new "];
        let has = |bar: &Bar, start: &str| bar.describe().lines().any(|line| line.starts_with(start));
        let mut main = window(Holds::Everything, FIX, 1200);
        main.named.used = [true; 2];
        main.hide(false);
        main.show_update(Some(("ready", "Update".into(), false)));
        see(&mut main, 1200);
        assert_eq!(everything.map(|start| has(&main, start)), [true; 7], "{}", main.describe());
        for (holds, rows) in [
            (Holds::Project("/code/orbit".into()), ["workspace local.orbit ", "workspace local.Fix_the_login "].as_slice()),
            (fix(), &["project local.orbit ", "workspace local.Fix_the_login "]),
            (Holds::Workspace("notes".into()), &["temp local.notes "]),
        ] {
            let mut bar = window(holds.clone(), FIX, 1200);
            bar.foot.on = false;
            bar.named.used = [true; 2];
            bar.hide(false);
            bar.show_update(Some(("ready", "Update".into(), false)));
            see(&mut bar, 1200);
            assert_eq!(everything.map(|start| has(&bar, start)), [false; 7], "{holds:?}: {}", bar.describe());
            assert!(["button sidebar ", "button new-workspace ", "button search "].iter().chain(rows).all(|start| has(&bar, start)), "{holds:?}: {}", bar.describe());
            // Its first row stands where the computer's heading does in the
            // main one, a temp project's a little under that as it does under
            // any heading, and the list goes as far down as the card.
            let first = |bar: &Bar| bar.list.places.iter().map(|place| place.rect.y).min().unwrap();
            assert!((0..=3).contains(&(first(&bar) - first(&main))), "{holds:?}");
            assert_eq!(bar.list_bottom(), bar.card().y + bar.card().height);
            assert_eq!((bar.bell_button(), bar.computers_button()), (None, None));
            // No rule is drawn where nothing is under it.
            let theme = Theme::named("dark").unwrap();
            let mut marks = vec![];
            bar.box_marks(&theme, &mut marks);
            assert!(marks.is_empty(), "{holds:?}");
        }
    }

    #[test]
    fn the_name_gives_way_before_chat_and_terminal_in_a_narrow_window() {
        for name in ["Fix", FIX, LONG] {
            let mut bar = window(fix(), name, 1600);
            let body = r#"{"list":[{"id":"dev","name":"Dev","command":"npm run dev","icon":"play","key":1,"source":"own","on":true}],"last":"dev"}"#;
            let actions = crate::app::actions::Actions::read(body, &crate::json::parse(body).unwrap()).unwrap();
            bar.projects.actions = Some(HashMap::from([("/code/orbit".to_owned(), actions)]));
            bar.look_at(3);
            bar.show_form(Some(true));
            let mut seen = Vec::new();
            for width in (330..1600).rev().step_by(5) {
                see(&mut bar, width);
                let (r, tab) = (place(&bar, "button window-name").unwrap(), place(&bar, "tab 3").unwrap());
                // The tile stays at any width, the name takes no more than
                // its share, and nothing stands on anything else.
                assert!(r.width == 28 || (29..=199).contains(&r.width), "{r:?} at {width}");
                assert_eq!(tab.x, r.x + r.width + 4, "at {width}");
                let tabs = ["tab 3", "tab 4"].into_iter().filter_map(|tab| place(&bar, tab));
                let mut across: Vec<_> = bar.tabs.actions.iter().map(|&(_, r)| r).chain(tabs).collect();
                across.sort_by_key(|r| r.x);
                assert!(across.windows(2).all(|two| two[0].x + two[0].width <= two[1].x), "{across:?} at {width}");
                let scene = bar.describe();
                let has = |start: &str| scene.lines().any(|line| line.starts_with(start));
                seen.push((place(&bar, "button panel").map_or(0, |r| r.x), !has("button actions.folded "), r.width > 28, has("forms strip ")));
            }
            seen.sort_by_key(|&(end, ..)| std::cmp::Reverse(end));
            let mut order: Vec<_> = seen.into_iter().map(|(_, actions, named, forms)| (actions, named, forms)).collect();
            order.dedup();
            assert_eq!(order, [(true, true, true), (false, true, true), (false, false, true), (false, false, false)], "{name}");
        }
    }

    #[test]
    fn the_first_tab_stands_as_near_to_a_name_that_is_cut_as_to_a_short_one() {
        for name in ["x", FIX, LONG, "payments-and-invoices-for-the-shops-of-the-harbours"] {
            let mut bar = window(fix(), name, 1600);
            bar.look_at(3);
            see(&mut bar, 1600);
            let named = f64::from(place(&bar, "button window-name").unwrap().width) - BEFORE - TILE - BETWEEN - AFTER;
            let drawn = Style::Tab.wide_in(name, MOST);
            assert!((0. ..=3.).contains(&(named - drawn)), "{name}: {named} for {drawn}");
        }
    }

    #[test]
    fn a_name_changed_in_the_strip_is_written_over_it() {
        let mut bar = window(fix(), FIX, 1200);
        bar.look_at(3);
        let name = place(&bar, "button window-name").unwrap();
        let (field, style) = bar.name_place(&Named::Workspace("fix".into())).unwrap();
        assert!(style == Style::Tab && field.y > name.y && field.y + field.height < name.y + name.height);
        assert!(field.x > name.x + 24 && field.width >= 150, "{field:?} {name:?}");
        // With the list there it is written in the row, as before.
        bar.hide(false);
        see(&mut bar, 1200);
        assert_eq!(bar.name_place(&Named::Workspace("fix".into())).map(|(_, style)| style), Some(Style::Name));
        assert!(bar.name_place(&Named::Workspace("notes".into())).is_none());
    }
}
