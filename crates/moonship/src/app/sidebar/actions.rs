//! The two quiet controls at the end of the strip: the project's action
//! used last, with a caret for the others, and Open In, with the editor
//! used last and a caret for the rest. In a narrow window they keep their
//! icons, then step away before a tab would.
use super::*;
use crate::app::actions::{Action, Actions, State};
use crate::app::projects::Workspace;

/// What they are written in: as Chat | Terminal is.
const STYLE: Style = Style::Message;
/// The room of a caret, and around an icon and a name.
const CARET: f64 = 18.0;
const PAD: f64 = 8.0;
/// What the tabs keep before the controls say their names, and before they
/// show at all.
const NAMED: f64 = 560.0;
const SHOWN: f64 = 460.0;

impl Bar {
    /// The workspace in front, and its project's actions where its
    /// computer tells them: none from one of before 0.29.
    pub fn front_actions(&self) -> Option<(&Workspace, &Actions)> {
        let ws = self.workspace_in_front()?;
        let actions = self.projects.actions.as_ref()?.get(&ws.root)?;
        Some((ws, actions))
    }

    /// How an action stands in a workspace, by its newest Terminal there.
    pub fn action_state(&self, ws: &Workspace, id: &str) -> State {
        crate::app::actions::state(id, ws.terminals.iter().filter_map(|t| Some((*t, self.facts.get(t)?))))
    }

    /// The action the button runs, and how it stands.
    fn button_action(&self) -> Option<(&Action, State)> {
        let (ws, actions) = self.front_actions()?;
        let action = actions.button()?;
        Some((action, self.action_state(ws, &action.id)))
    }

    /// The texts the controls are measured by.
    pub(super) fn action_texts(&self) -> Vec<(Style, String)> {
        let mut texts = vec![(STYLE, ADD.to_owned())];
        if let Some((_, actions)) = self.front_actions() {
            texts.extend(actions.list.iter().map(|a| (STYLE, a.name.clone())));
        }
        texts.extend(self.editor.map(|name| (STYLE, name.to_owned())));
        texts
    }

    /// Places the two controls with their right edge at `end`, as much of
    /// them as leaves the tabs from `x` their room: where the strip goes on
    /// from.
    pub(super) fn place_actions(&self, strip: &mut tabs::Strip, x: i32, mut end: i32, y: i32) -> i32 {
        let px = |n: f64| self.px(n);
        let side = px(size::TAB);
        let room = end - x;
        if room < px(SHOWN) {
            return end;
        }
        let named = room >= px(NAMED);
        let caret = px(CARET);
        let rect = |x: i32, width: i32| Rect { x, y, width, height: side };
        if let Some(name) = self.editor {
            let main = if named { px(PAD + 16. + 6.) + self.wide(STYLE, name) + px(4.) } else { side };
            end -= caret;
            strip.actions.push((Button::Editors, rect(end, caret)));
            end -= main;
            strip.actions.push((Button::OpenIn, rect(end, main)));
            end -= px(6.);
        }
        if self.front_actions().is_some() {
            let name = self.button_action().map_or(ADD, |(action, _)| action.name.as_str());
            let main = if named { px(PAD + 16. + 6.) + self.wide(STYLE, name) + px(4.) } else { side };
            end -= caret;
            strip.actions.push((Button::Actions, rect(end, caret)));
            end -= main;
            strip.actions.push((Button::Run, rect(end, main)));
            end -= px(6.);
        }
        end
    }

    /// The editor Open In names, measured and placed anew.
    pub fn set_editor(&mut self, name: Option<&'static str>) {
        self.editor = name;
        self.measured = false;
        self.lay_out_main();
    }

    /// Whether a running action's arc turns.
    pub(super) fn actions_turn(&self) -> bool {
        self.tabs.actions.iter().any(|(button, _)| *button == Button::Run) && self.button_action().is_some_and(|(_, state)| state.running())
    }

    /// One of them, with its caret drawn as one control: a face where the
    /// pointer is, a hairline between the two.
    pub(super) fn action_marks(&self, button: Button, r: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let over = self.lit.get() == Some(button) || self.pointer.is_some_and(|(x, y)| r.contains(x, y));
        let mut p = Paint { marks, scale: self.scale };
        if over {
            p.fill(r, 7., c.hover);
        }
        let ink = if over { c.label } else { c.secondary };
        match button {
            Button::Actions | Button::Editors => {
                p.sized(r, Icon::Down, 11., ink);
                // A hairline parts it from its button, where the pointer
                // rests on neither.
                if !over {
                    let line = Rect { x: r.x, y: r.y + p.px(8.), width: p.px(1.).max(1), height: r.height - p.px(16.) };
                    p.fill(line, 0., c.rule);
                }
            }
            Button::Run => {
                let (icon, name, state) = match self.button_action() {
                    Some((action, state)) => (action.glyph(), action.name.as_str(), state),
                    None => (Icon::Play, ADD, State::Idle),
                };
                let (icon, tone) = match state {
                    State::Running(_) => (Icon::Spinner(self.spin), Some(c.status[1])),
                    State::Failed(..) => (Icon::Problem, Some(c.status[4])),
                    State::Done(_) => (icon, Some(c.status[3])),
                    State::Idle | State::Stopped(_) => (icon, None),
                };
                let named = r.width > r.height;
                let at = if named { Rect { x: r.x + p.px(PAD), width: p.px(16.), ..r } } else { r };
                p.sized(at, icon, if matches!(icon, Icon::Spinner(_)) { 14. } else { 15. }, tone.unwrap_or(ink));
                if named {
                    let x = r.x + p.px(PAD + 16. + 6.);
                    p.text(Rect { x, width: r.x + r.width - x, ..r }, name, STYLE, Align::Start, if state.running() { c.label } else { ink });
                }
            }
            Button::OpenIn => {
                let named = r.width > r.height;
                let at = if named { Rect { x: r.x + p.px(PAD), width: p.px(16.), ..r } } else { r };
                p.sized(at, Icon::OpenOut, 15., ink);
                if named && let Some(name) = self.editor {
                    let x = r.x + p.px(PAD + 16. + 6.);
                    p.text(Rect { x, width: r.x + r.width - x, ..r }, name, STYLE, Align::Start, ink);
                }
            }
            _ => {}
        }
    }

    /// What `describe` says after a control's place: the action's name and
    /// how it stands, the editor's name.
    pub(super) fn action_words(&self, button: Button) -> String {
        match button {
            Button::Run => match self.button_action() {
                Some((action, state)) => format!(" {} {}", action.name, state.words()),
                None => format!(" {ADD}"),
            },
            Button::OpenIn => self.editor.map(|name| format!(" {name}")).unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// What the pointer resting on one says.
    pub(super) fn action_tip(&self, button: Button) -> Option<String> {
        let linux = cfg!(target_os = "linux");
        match button {
            Button::Run => Some(match self.button_action() {
                Some((action, State::Running(_))) => format!("{} runs · Press to see it, restart or stop it", action.name),
                Some((action, State::Failed(_, code))) => format!("{} ended with {code} · Press to run it again", action.name),
                Some((action, _)) if linux => format!("Run {} (Ctrl+Shift+R)", action.name),
                Some((action, _)) => format!("Run {} (⌘R)", action.name),
                None => "Add the commands this project runs: dev, test, lint, build".into(),
            }),
            Button::Actions => Some("Other actions, and Edit Actions…".into()),
            Button::OpenIn => self.editor.map(|name| if linux { format!("Open in {name} (Ctrl+Alt+Shift+O)") } else { format!("Open in {name} (⌥⌘O)") }),
            Button::Editors => Some("Open in another editor".into()),
            _ => None,
        }
    }
}

/// What the button says while the project has no action.
pub(super) const ADD: &str = "Add Action";
