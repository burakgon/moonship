//! The two quiet controls at the end of the strip: the project's action
//! used last, with a caret for the others, and Open In, with the editor
//! used last and a caret for the rest. Each says its name; the action's
//! has a mark only for how it stands: running, failed or done, and the port
//! its server said it listens on. Where their
//! names would leave the tabs too little room, both fold into one "…" with
//! both menus, which still tells how the action stands. They fold before
//! Chat | Terminal goes.
use super::*;
use crate::app::actions::{Action, Actions, State};
use crate::app::projects::Workspace;

/// What they are written in: as Chat | Terminal is.
const STYLE: Style = Style::Message;
/// The room of a caret, and around an icon and a name.
const CARET: f64 = 18.0;
const PAD: f64 = 8.0;
/// What the tabs keep before the controls say their names: two or three
/// tabs that can be read.
pub(super) const NAMED: f64 = 320.0;
/// The room of the mark before the action's name, with the gap after it.
const MARK: f64 = 16.0 + 6.0;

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

    /// The port the server of a running action said it listens on.
    fn listens(&self, state: State) -> Option<u16> {
        match state {
            State::Running(terminal) => self.listening.get(&terminal).copied(),
            _ => None,
        }
    }

    /// Tells the ports that servers said, by their Terminals: whether that
    /// changes what the button says, which is then to be placed anew.
    pub fn set_listening(&mut self, ports: HashMap<u32, u16>) -> bool {
        let changed = self.listening != ports;
        self.listening = ports;
        self.measured &= !changed;
        changed
    }

    /// The texts the controls are measured by.
    pub(super) fn action_texts(&self) -> Vec<(Style, String)> {
        let mut texts = vec![(STYLE, ADD.to_owned())];
        if let Some((_, actions)) = self.front_actions() {
            texts.extend(actions.list.iter().flat_map(|a| [(STYLE, a.name.clone()), (STYLE, format!("{} running", a.name)), (STYLE, at_port(a, ANY)), (STYLE, format!("{} failed", a.name))]));
            texts.extend(self.button_action().and_then(|(a, state)| Some((STYLE, at_port(a, self.listens(state)?)))));
        }
        texts.extend(self.editor.map(|name| (STYLE, format!("Open in {name}"))));
        texts
    }

    /// What the two controls say now: the action's button as its action
    /// stands, or "Add Action…"; "Open in" the editor used last. None where
    /// there is none.
    fn shown_actions(&self) -> (Option<String>, Option<String>) {
        let action = self.front_actions().map(|_| self.button_action().map_or_else(|| ADD.to_owned(), |(action, state)| run_name(action, state, self.listens(state))));
        (action, self.editor.map(|name| format!("Open in {name}")))
    }

    /// How wide a control is that says `name`, with the mark of how its
    /// action stands before it where it has one.
    fn named_wide(&self, name: &str, marked: bool) -> i32 {
        self.px(PAD + if marked { MARK } else { 0. }) + self.wide(STYLE, name) + self.px(4.)
    }

    /// The widest the action's button gets: running, at a port or failed,
    /// with its mark, or waiting, without one.
    fn run_widest(&self) -> i32 {
        match self.button_action() {
            Some((action, _)) => {
                let marked = |words: String| self.named_wide(&words, true);
                self.named_wide(&action.name, false).max(marked(format!("{} running", action.name))).max(marked(at_port(action, ANY))).max(marked(format!("{} failed", action.name)))
            }
            None => self.named_wide(ADD, false),
        }
    }

    /// The room the two controls take folded into one "…", with the gap
    /// after it: none where there is neither.
    pub(super) fn folded_room(&self) -> i32 {
        match self.shown_actions() {
            (None, None) => 0,
            _ => self.px(size::TAB + 6.),
        }
    }

    /// Places the two controls with their right edge at `end`: by their
    /// names where the tabs from `x` keep their room beside them at the
    /// widest the action's button gets, so that the strip stays as the
    /// action starts and ends; else folded into one "…". Where the strip
    /// goes on from.
    pub(super) fn place_actions(&self, strip: &mut tabs::Strip, x: i32, mut end: i32, y: i32) -> i32 {
        let px = |n: f64| self.px(n);
        let side = px(size::TAB);
        let caret = px(CARET);
        let rect = |x: i32, width: i32| Rect { x, y, width, height: side };
        let (action, editor) = self.shown_actions();
        if action.is_none() && editor.is_none() {
            return end;
        }
        let widest = action.as_ref().map_or(0, |_| self.run_widest() + caret + px(6.)) + editor.as_deref().map_or(0, |name| self.named_wide(name, false) + caret + px(6.));
        if end - x - widest < px(NAMED) {
            end -= side;
            strip.actions.push((Button::Folded, rect(end, side)));
            return end - px(6.);
        }
        if let Some(name) = editor.as_deref() {
            let main = self.named_wide(name, false);
            end -= caret;
            strip.actions.push((Button::Editors, rect(end, caret)));
            end -= main;
            strip.actions.push((Button::OpenIn, rect(end, main)));
            end -= px(6.);
        }
        if let Some(name) = action.as_deref() {
            let main = self.named_wide(name, self.run_mark().is_some());
            end -= caret;
            strip.actions.push((Button::Actions, rect(end, caret)));
            end -= main;
            strip.actions.push((Button::Run, rect(end, main)));
            end -= px(6.);
        }
        end
    }

    /// The page in front alone whose menu is in the one "…" the actions
    /// fold into: two side by side would look the same.
    pub fn page_folded(&self) -> Option<u32> {
        self.place_of(Button::Folded).and_then(|_| self.page_alone())
    }

    /// The mark before the action's name: how it stands, where it runs, its
    /// server is up, it failed or did its work; none while it waits to be
    /// run.
    fn run_mark(&self) -> Option<(Icon, usize)> {
        match self.button_action()?.1 {
            state if self.listens(state).is_some() => Some((Icon::Play, 3)),
            State::Running(_) => Some((Icon::Spinner(self.spin), 1)),
            State::Failed(..) => Some((Icon::Problem, 4)),
            State::Done(_) => Some((Icon::Complete, 3)),
            State::Idle | State::Stopped(_) => None,
        }
    }

    /// The editor Open In names, measured and placed anew.
    pub fn set_editor(&mut self, name: Option<&'static str>) {
        self.editor = name;
        self.measured = false;
        self.lay_out_main();
    }

    /// Whether a running action's arc turns: until its server is up.
    pub(super) fn actions_turn(&self) -> bool {
        self.tabs.actions.iter().any(|(button, _)| matches!(button, Button::Run | Button::Folded)) && self.button_action().is_some_and(|(_, state)| state.running() && self.listens(state).is_none())
    }

    /// One of them, with its caret drawn as one control: a face where the
    /// pointer is, a hairline between the two.
    pub(super) fn action_marks(&self, button: Button, r: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let over = crate::app::look::lit(r, self.pointer.is_some_and(|(x, y)| r.contains(x, y))) || self.lit.get() == Some(button);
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
                let (name, state) = match self.button_action() {
                    Some((action, state)) => (run_name(action, state, self.listens(state)), state),
                    // "Add Action…" promises no run: no mark.
                    None => (ADD.to_owned(), State::Idle),
                };
                let mut x = r.x + p.px(PAD);
                if let Some((icon, tone)) = self.run_mark() {
                    p.sized(Rect { x, width: p.px(16.), ..r }, icon, if matches!(icon, Icon::Spinner(_)) { 14. } else { 15. }, c.status[tone]);
                    x += p.px(MARK);
                }
                let ink = if state.running() { c.label } else if matches!(state, State::Failed(..)) { c.status[4] } else { ink };
                p.text(Rect { x, width: r.x + r.width - x, ..r }, &name, STYLE, Align::Start, ink);
            }
            Button::Folded => {
                let (icon, tone) = match self.button_action().map(|(_, state)| state) {
                    Some(State::Running(_) | State::Failed(..)) => self.run_mark().map_or((Icon::More, None), |(icon, tone)| (icon, Some(c.status[tone]))),
                    _ => (Icon::More, None),
                };
                p.sized(r, icon, if matches!(icon, Icon::Spinner(_)) { 14. } else { 15. }, tone.unwrap_or(ink));
            }
            Button::OpenIn => {
                if let Some(name) = self.editor {
                    let x = r.x + p.px(PAD);
                    p.text(Rect { x, width: r.x + r.width - x, ..r }, &format!("Open in {name}"), STYLE, Align::Start, ink);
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
                Some((action, state)) => format!(" {} {}{}", action.name, state.words(), self.listens(state).map(|port| format!(" {port}")).unwrap_or_default()),
                None => format!(" {ADD}"),
            },
            Button::OpenIn => self.editor.map(|name| format!(" {name}")).unwrap_or_default(),
            Button::Folded => self.button_action().map(|(action, state)| format!(" {} {}{}", action.name, state.words(), self.listens(state).map(|port| format!(" {port}")).unwrap_or_default())).unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// "Dev is running", and on what port once its server said it.
    fn runs_at(&self, action: &Action, state: State) -> String {
        match self.listens(state) {
            Some(port) => format!("{} is running on port {port}", action.name),
            None => format!("{} is running", action.name),
        }
    }

    /// What the pointer resting on one says.
    pub(super) fn action_tip(&self, button: Button) -> Option<String> {
        use crate::app::{menus::Command, shortcuts::hint};
        match button {
            Button::Run => Some(match self.button_action() {
                Some((action, state @ State::Running(_))) => format!("{}: press to see it, restart or stop it", self.runs_at(action, state)),
                Some((action, State::Failed(_, code))) => format!("{} failed (exit {code}): press to run it again", action.name),
                Some((action, _)) => hint(&format!("Run {}", action.name), Command::RunAction),
                None => "Add the commands this project runs: dev, test, lint, build".into(),
            }),
            Button::Actions => Some("Other actions, and Edit Actions…".into()),
            Button::OpenIn => self.editor.map(|name| hint(&format!("Open in {name}"), Command::OpenInEditor)),
            Button::Editors => Some("Open in another editor".into()),
            Button::Folded => {
                let holds = if self.page_folded().is_some() { "This page, actions and Open In" } else { "Actions and Open In" };
                Some(match self.button_action() {
                    Some((action, state @ State::Running(_))) => format!("{} · {holds}", self.runs_at(action, state)),
                    Some((action, State::Failed(_, code))) => format!("{} failed (exit {code}) · {holds}", action.name),
                    Some((action, _)) => format!("{} · {holds}", hint(&format!("Run {}", action.name), Command::RunAction)),
                    None => holds.into(),
                })
            }
            _ => None,
        }
    }
}

/// What the button says while the project has no action.
pub(super) const ADD: &str = "Add Action…";

/// A port as wide as any.
const ANY: u16 = 20000;

/// "Dev · 21340": an action whose server listens there.
fn at_port(action: &Action, port: u16) -> String {
    format!("{} · {port}", action.name)
}

/// What the Run button says as its action stands: its name, and that it
/// runs, where its server listens, or that it failed (0.31).
fn run_name(action: &Action, state: State, listens: Option<u16>) -> String {
    match (state, listens) {
        (State::Running(_), Some(port)) => at_port(action, port),
        (State::Running(_), None) => format!("{} running", action.name),
        (State::Failed(..), _) => format!("{} failed", action.name),
        _ => action.name.clone(),
    }
}
