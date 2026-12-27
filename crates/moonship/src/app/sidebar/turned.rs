//! What the strip says at its end of a conversation in its own Terminal,
//! where Moonship writes nothing (0.50): the folder its agent made while it
//! has no project, which a press turns into one; and where it goes on since it
//! has one, with the way back while there is that. A chat says both itself.
use super::*;
use crate::app::{
    look::{fit_path, link_ink},
    page::cut,
    projects::{Made, Moved},
    text_field::visible,
};
use std::fmt::Write as _;

enum Told<'a> {
    Made(&'a Made),
    Moved(&'a Moved),
}

/// How one of its words is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ink {
    /// A folder's name.
    Name,
    Plain,
    Link,
}

/// As much of it as there is room for: its sign and the words after it.
#[derive(Default)]
pub(super) struct Turned {
    rect: Rect,
    words: Vec<(Rect, String, Ink)>,
}

const TURN: &str = "Turn into Project…";
const GOES_ON: &str = "Goes on in";
const UNDO: &str = "Undo";
const SIGN: f64 = 14.;
/// Before the sign, between that and the words, and after them.
const BEFORE: f64 = 9.;
const GAP: f64 = 7.;
const AFTER: f64 = 11.;
/// Between two words.
const SPACE: f64 = 5.;
/// The most a folder takes.
const MOST: f64 = 240.;

impl Ink {
    fn style(self) -> Style {
        if self == Self::Name { Style::Tab } else { Style::Entry }
    }
}

impl Bar {
    /// What there is to say of the conversation in front, and whose it is. Not
    /// while its agent works, or asks: the folder may not be done then.
    fn told_turned(&self) -> Option<(u32, Told<'_>)> {
        let id = self.focus().filter(|&id| self.chat_of(id).is_none() && self.form != Some(true))?;
        let offers = &self.projects.offers;
        let moved = offers.moved(id).map(Told::Moved);
        let free = || self.facts.get(&id).is_some_and(|facts| !matches!(facts.attention_status(), "working" | "blocked"));
        moved.or_else(|| offers.made(id).last().filter(|_| free()).map(Told::Made)).map(|told| (id, told))
    }

    /// Places it with its right edge at `end`, no wider than `room` where less
    /// says it too. Where the strip goes on from.
    pub(super) fn place_turned(&self, strip: &mut tabs::Strip, end: i32, y: i32, room: i32) -> i32 {
        let Some((_, told)) = self.told_turned() else { return end };
        let px = |n: f64| self.px(n);
        let side = px(size::TAB);
        let wide = |ink: Ink, words: &str| (ink.style().wide(words) * self.scale).ceil() as i32 + 1;
        let sign = px(BEFORE + SIGN);
        // Its words in fewer and fewer, the last its sign alone.
        let (button, said): (Button, Vec<Vec<(String, Ink)>>) = match told {
            Told::Made(made) => {
                let name = |room: i32| (cut(Style::Tab, &visible(&made.name), room.min(px(MOST)), self.scale), Ink::Name);
                let turn = || (TURN.to_owned(), Ink::Link);
                let rest = sign + px(GAP + SPACE + AFTER) + wide(Ink::Link, TURN);
                (Button::Turn, vec![vec![name(i32::MAX), turn()], vec![name((room - rest).max(px(60.))), turn()], vec![turn()], vec![]])
            }
            Told::Moved(moved) => {
                let path = |room: i32| (fit_path(&self.abbreviate(&visible(&moved.folder)), Style::Tab, room.min(px(MOST)), self.scale), Ink::Name);
                let goes = || (GOES_ON.to_owned(), Ink::Plain);
                let undo = side.max(wide(Ink::Name, UNDO) + 2 * px(GAP)) + px(SPACE);
                let rest = sign + px(GAP + SPACE + GAP) + wide(Ink::Plain, GOES_ON) + undo;
                (Button::TurnBack, vec![vec![goes(), path(i32::MAX)], vec![goes(), path((room - rest).max(px(60.)))], vec![path((room - rest).max(px(60.)))], vec![]])
            }
        };
        let back = button == Button::TurnBack;
        let undo = if back { wide(Ink::Name, UNDO) + 2 * px(GAP) } else { 0 };
        let whole = |words: &Vec<(String, Ink)>| {
            let all: i32 = words.iter().map(|(words, ink)| wide(*ink, words)).sum::<i32>() + (words.len() as i32 - 1).max(0) * px(SPACE);
            match (words.is_empty(), back) {
                (false, false) => sign + px(GAP) + all + px(AFTER),
                (false, true) => sign + px(GAP) + all + px(GAP) + undo,
                (true, false) => side,
                (true, true) => undo,
            }
        };
        let words = said.iter().find(|words| whole(words) <= room).or(said.last()).cloned().unwrap_or_default();
        let width = whole(&words);
        let rect = Rect { x: end - width, y, width, height: side };
        let mut x = rect.x + sign + px(GAP);
        let words = words
            .into_iter()
            .map(|(words, ink)| {
                let r = Rect { x, width: wide(ink, &words), ..rect };
                x += r.width + px(SPACE);
                (r, words, ink)
            })
            .collect();
        strip.actions.push((button, if back { Rect { x: end - undo, width: undo, ..rect } } else { rect }));
        strip.turned = Turned { rect, words };
        rect.x - px(GAP)
    }

    /// Draws it under, or as, its button.
    pub(super) fn turned_marks(&self, button: Button, r: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let over = crate::app::look::lit(r, self.pointer.is_some_and(|(x, y)| r.contains(x, y)));
        let mut p = Paint { marks, scale: self.scale };
        p.fill(r, 8., if over { c.tab } else { c.hover });
        let turned = &self.tabs.turned;
        let back = button == Button::TurnBack;
        let sign = Rect { x: turned.rect.x + p.px(BEFORE), width: p.px(SIGN), ..turned.rect };
        if !turned.words.is_empty() {
            p.sized(sign, Icon::Folder, SIGN, c.secondary);
        } else if !back {
            p.sized(r, Icon::Folder, 16., c.secondary);
        }
        for (r, words, ink) in &turned.words {
            let color = match ink {
                Ink::Name => c.label,
                Ink::Plain => c.secondary,
                Ink::Link => link_ink(theme),
            };
            p.text(*r, words, ink.style(), Align::Start, color);
        }
        if back {
            p.text(r, UNDO, Style::Tab, Align::Center, c.label);
        }
    }

    /// What a press on its button is about: the Terminal, and the folder that
    /// becomes a project; none where the conversation goes back.
    pub fn turns(&self) -> Option<(u32, Option<String>)> {
        let (id, told) = self.told_turned()?;
        Some((id, match told {
            Told::Made(made) => Some(made.folder.clone()),
            Told::Moved(_) => None,
        }))
    }

    /// The whole way of that folder, and what stayed behind where it was.
    pub(super) fn turned_tip(&self, button: Button) -> Option<String> {
        let (_, told) = self.told_turned().filter(|_| matches!(button, Button::Turn | Button::TurnBack))?;
        Some(match told {
            Told::Made(made) => visible(&made.folder),
            Told::Moved(moved) if moved.left.is_empty() => visible(&moved.folder),
            Told::Moved(moved) => format!("{} · {}", visible(&moved.folder), visible(&moved.left)),
        })
    }

    pub(super) fn describe_turned(&self, out: &mut String) {
        let turned = &self.tabs.turned;
        if turned.rect.width > 0 {
            let words = turned.words.iter().map(|(_, words, _)| words.as_str()).collect::<Vec<_>>().join(" ");
            let _ = writeln!(out, "turned strip {} {words}", turned.rect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{glyphs, middle, place};
    use super::*;
    use crate::app::projects;

    /// A conversation in the home folder in Terminal 7, and another beside it
    /// that has a project, in a window `width` wide.
    fn window(told: &str, status: &str, width: usize) -> Bar {
        let mut bar = Bar::new(Shared::default());
        bar.home = "/home/ada".into();
        bar.sidebar.rows.extend([7, 8].map(Node::Terminal));
        bar.projects = projects::listed_as(&format!(
            r#"{{"version":1,"turns":1,"agents":[],"workspaces":[{{"id":"a","project":"orbit","root":"/home/ada/orbit","name":"orbit","folder":"/home/ada/orbit","branch":"","terminals":[8]{}}}],
                "temps":[{{"id":"t","project":"ada","root":"/home/ada","name":"ada","folder":"/home/ada","branch":"","terminals":[7],"temp":true,"general":true{}}}]}}"#,
            if told.starts_with("moved") { format!(r#","moved":[{{"terminal":8,"folder":"/home/ada/orbit","left":"rename.py"}}]"#) } else { String::new() },
            if told.starts_with("made") { r#","made":[{"terminal":7,"folder":"/home/ada/one","name":"one"},{"terminal":7,"folder":"/home/ada/foto-adlari","name":"foto-adlari"}]"# } else { "" },
        ));
        for id in [7, 8] {
            bar.facts.insert(id, Facts { id, status: status.into(), app: "claude".into(), program: "claude".into(), ..Facts::default() });
        }
        bar.lay_out((width, 800), 1.);
        bar.groups_changed("local", vec![list::Group::local()]);
        bar.look_at(if told.starts_with("moved") { 8 } else { 7 });
        bar.measure(&mut glyphs(1.));
        bar
    }

    fn said(bar: &Bar) -> Option<String> {
        let scene = bar.describe();
        Some(scene.lines().find(|line| line.starts_with("turned strip "))?.splitn(7, ' ').nth(6)?.to_owned())
    }

    #[test]
    fn the_folder_an_agent_made_in_its_terminal_is_offered_as_a_project_at_the_end_of_its_tabs() {
        let mut bar = window("made", "idle", 1300);
        // Of several the last.
        assert_eq!(said(&bar).as_deref(), Some("foto-adlari Turn into Project…"));
        let (button, panel, tab) = (place(&bar, "button turn").unwrap(), place(&bar, "button panel").unwrap(), place(&bar, "tab 7").unwrap());
        assert!(button.x > tab.x + tab.width && button.x + button.width < panel.x, "{}", bar.describe());
        let (x, y) = middle(button);
        assert_eq!(bar.button_at(x, y), Some(Button::Turn));
        assert!(bar.point_at(Some((x, y))));
        assert_eq!(bar.tip().as_deref(), Some("/home/ada/foto-adlari"));
        assert_eq!(bar.turns(), Some((7, Some("/home/ada/foto-adlari".into()))));
        // Not while its agent works or asks, not beside its chat, and not of
        // another conversation.
        for status in ["working", "blocked"] {
            assert_eq!(said(&window("made", status, 1300)), None, "{status}");
        }
        bar.show_form(Some(true));
        bar.measure(&mut glyphs(1.));
        assert_eq!((said(&bar), bar.turns()), (None, None));
        bar.show_form(None);
        bar.look_at(8);
        bar.measure(&mut glyphs(1.));
        assert_eq!(said(&bar), None);
        assert_eq!(said(&window("", "idle", 1300)), None);
    }

    #[test]
    fn where_a_conversation_goes_on_stands_there_with_the_way_back() {
        // Also while its agent works: the computer says when it is over.
        for status in ["idle", "working"] {
            let mut bar = window("moved", status, 1300);
            assert_eq!(said(&bar).as_deref(), Some("Goes on in ~/orbit"));
            let (x, y) = middle(place(&bar, "button turn-back").unwrap());
            assert_eq!((bar.button_at(x, y), bar.turns()), (Some(Button::TurnBack), Some((8, None))));
            assert!(bar.point_at(Some((x, y))));
            assert_eq!(bar.tip().as_deref(), Some("/home/ada/orbit · rename.py"));
        }
    }

    #[test]
    fn in_a_narrow_strip_it_says_less_and_the_tabs_keep_their_room() {
        let mut before = usize::MAX;
        for width in [1300, 900, 760, 640, 560] {
            for told in ["made", "moved"] {
                let mut bar = window(told, "idle", width);
                bar.hide(true);
                bar.measure(&mut glyphs(1.));
                let button = place(&bar, if told == "made" { "button turn" } else { "button turn-back" }).unwrap();
                let tab = place(&bar, if told == "made" { "tab 7" } else { "tab 8" }).unwrap();
                let add = place(&bar, "button new-tab").unwrap();
                assert!(tab.width >= 84 && add.x + add.width <= button.x, "{told} at {width}: {}", bar.describe());
                if told == "made" {
                    let words = said(&bar).unwrap_or_default().len();
                    assert!(words <= before, "{width}");
                    before = words;
                }
            }
        }
    }
}
