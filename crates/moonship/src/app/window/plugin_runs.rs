//! The commands of a computer's Plugins in the window: in the actions'
//! menu and in Search, run in the workspace in front by their word, which
//! that computer's Core resolves (ADR-0081).
use super::*;
use super::menu::{Menu, Offer};
use crate::app::finder::PluginRun;
use crate::app::plugins::Plugin;

/// What a menu item of theirs does: run a command of a Plugin in a
/// workspace, by their ids, with the agent named or the one last chosen.
#[derive(Clone)]
pub(super) struct PluginAct {
    pub workspace: String,
    pub plugin: String,
    pub command: String,
    pub agent: Option<String>,
}

/// The project a panel's rows were asked for: its computer, its root, and
/// the edition of that computer's list, which a value kept changes.
type Asked = (String, String, u64);

/// The rows of the Plugins' panels of the project in front, as its computer
/// last told them.
#[derive(Default)]
pub(super) struct Panels {
    asked: Option<Asked>,
    pub(super) shown: Vec<(String, Vec<crate::plugins::panel::Row>)>,
    answer: Option<mpsc::Receiver<(Asked, Vec<(String, Vec<crate::plugins::panel::Row>)>)>>,
}

impl Viewer {
    /// On each wake, while the Plugins' panel shows: its rows asked for
    /// again once the project in front or its computer's list changed, and
    /// taken in once told.
    pub(super) fn tend_plugin_panels(&mut self, view: View) {
        if let Some(answer) = &self.plugin_panels.answer {
            match answer.try_recv() {
                Ok((asked, shown)) => {
                    if self.plugin_panels.asked.as_ref() == Some(&asked) {
                        self.plugin_panels.shown = shown;
                        view.request_frame();
                    }
                    self.plugin_panels.answer = None;
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.plugin_panels.answer = None,
            }
        }
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.panel == sidebar::Panel::Plugins && bar.panel_area().is_some()) else { return };
        let Some(ws) = bar.workspace_in_front() else { return };
        let asked = (self.connection.name().to_owned(), ws.root.clone(), bar.projects.generation);
        if self.plugin_panels.asked.as_ref() == Some(&asked) {
            return;
        }
        let panels: Vec<(String, String, String)> = bar.projects.plugins.iter().flatten().filter(|plugin| plugin.on).filter_map(|plugin| Some((plugin.id.clone(), plugin.panel.clone()?.0, plugin.panel.clone()?.1))).collect();
        self.plugin_panels.asked = Some(asked.clone());
        let (route, waker, (tx, rx)) = (self.connection.clone(), view.waker(), mpsc::channel());
        let spawned = std::thread::Builder::new().name("plugin-panels".into()).spawn(move || {
            let root = asked.1.clone();
            let shown = panels.into_iter().map(|(id, name, data)| {
                let value = crate::app::projects::request(&route, &["plugin-data", &id, &root, &data]).unwrap_or_default();
                (name, crate::plugins::panel::rows(&value))
            }).collect();
            if tx.send((asked, shown)).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.plugin_panels.answer = Some(rx);
        }
    }

    /// The rows of the Plugins' panels in `area`, each panel under its name;
    /// a tone in Moonship's own colours.
    pub(super) fn draw_plugin_panels(&self, area: Rect, marks: &mut Vec<Mark<'_>>) {
        use crate::app::card::Paint;
        use crate::app::glyphs::Style;
        use crate::app::renderer::Align;
        use crate::plugins::panel::Tone;
        let c = &self.theme.chrome;
        let mut p = Paint { marks, scale: self.glyphs.scale };
        let (pad, line) = (p.px(12.), p.px(20.));
        let mut y = area.y + p.px(8.);
        let width = area.width - 2 * pad;
        let row = |y: i32, height: i32| Rect { x: area.x + pad, y, width, height };
        if self.plugin_panels.shown.iter().all(|(_, rows)| rows.is_empty()) {
            p.text(row(y, line), "Nothing found here yet. Run a plugin's command from the actions' menu or Search.", Style::Note, Align::Start, c.secondary);
            return;
        }
        for (name, rows) in &self.plugin_panels.shown {
            if y > area.y + area.height {
                break;
            }
            p.text(row(y, line), name, Style::Section, Align::Start, c.label);
            y += line + p.px(4.);
            for told in rows {
                let ink = match told.tone {
                    Tone::Good => c.status[3],
                    Tone::Bad => c.status[4],
                    Tone::Warn => c.status[2],
                    Tone::Unknown => c.tertiary,
                };
                let dot = p.px(8.);
                p.fill(Rect { x: area.x + pad, y: y + (line - dot) / 2, width: dot, height: dot }, 4., crate::app::card::tint(ink, 255));
                let text = Rect { x: area.x + pad + p.px(16.), width: width - p.px(16.), ..row(y, line) };
                p.text(text, &told.label, Style::Message, Align::Start, c.label);
                p.text(text, &told.value, Style::Note, Align::End, c.secondary);
                y += line;
                if !told.detail.is_empty() {
                    p.text(Rect { y, ..text }, &told.detail, Style::Note, Align::Start, c.tertiary);
                    y += line;
                }
            }
            y += p.px(12.);
        }
    }

    /// The Plugins that are on, of the computer of this window.
    fn plugins_on(&self) -> Vec<&Plugin> {
        let Some(bar) = &self.bar else { return vec![] };
        bar.projects.plugins.iter().flatten().filter(|plugin| plugin.on).collect()
    }

    /// Search's rows of the commands of the Plugins, for the workspace in
    /// front.
    pub(super) fn plugin_runs(&self) -> Vec<PluginRun> {
        let Some(ws) = self.bar.as_ref().and_then(|bar| bar.workspace_in_front()) else { return vec![] };
        let mut runs = vec![];
        for plugin in self.plugins_on() {
            if let Some(screen) = &plugin.screen {
                runs.push(PluginRun { workspace: ws.id.clone(), plugin: plugin.id.clone(), plugin_name: plugin.name.clone(), command: String::new(), name: format!("Open {}", screen.name) });
            }
            for command in &plugin.commands {
                runs.push(PluginRun { workspace: ws.id.clone(), plugin: plugin.id.clone(), plugin_name: plugin.name.clone(), command: command.id.clone(), name: command.name.clone() });
            }
        }
        runs
    }

    /// The items of the Plugins' commands in the actions' menu: each with
    /// the agent last chosen, and the others beside it.
    pub(super) fn plugin_items(&self, menu: &mut Menu) {
        let Some(ws) = self.bar.as_ref().and_then(|bar| bar.workspace_in_front()) else { return };
        let plugins = self.plugins_on();
        if plugins.is_empty() {
            return;
        }
        let agents: Vec<String> = self.bar.as_ref().map(|bar| bar.projects.agents.clone()).unwrap_or_default();
        for plugin in plugins {
            menu.heading(plugin.name.clone());
            if let Some(screen) = &plugin.screen {
                menu.add(format!("Open {}", screen.name), Offer::PluginScreen(plugin.id.clone()));
            }
            for command in &plugin.commands {
                let act = |agent: Option<&str>| Offer::Plugin(PluginAct { workspace: ws.id.clone(), plugin: plugin.id.clone(), command: command.id.clone(), agent: agent.map(str::to_owned) });
                let title = if command.input.is_some() { format!("{}…", command.name) } else { command.name.clone() };
                menu.add(title.clone(), act(None));
                if command.agent && agents.len() > 1 {
                    let mut with = Menu::new();
                    for agent in &agents {
                        with.add(agent.clone(), act(Some(agent)));
                    }
                    menu.sub(format!("{title} With"), with);
                }
            }
        }
        menu.rule();
    }

    /// Search chose a command of a Plugin, or its screen where it names none.
    pub(super) fn run_plugin_found(&mut self, view: View, workspace: &str, plugin: &str, command: &str) {
        if command.is_empty() {
            return self.open_plugin_screen(view, plugin);
        }
        self.take_plugin_act(view, PluginAct { workspace: workspace.to_owned(), plugin: plugin.to_owned(), command: command.to_owned(), agent: None });
    }

    /// Opens a Terminal of the workspace that runs the command, by its word.
    pub(super) fn take_plugin_act(&mut self, view: View, act: PluginAct) {
        let found = self.bar.as_ref().and_then(|bar| {
            let ws = bar.projects.saved().find(|ws| ws.id == act.workspace)?.clone();
            let plugin = bar.projects.plugins.iter().flatten().find(|plugin| plugin.id == act.plugin)?.clone();
            Some((ws, plugin))
        });
        let Some((ws, plugin)) = found else { return self.opening_failed(view, "This plugin is gone.") };
        let Some(command) = plugin.commands.iter().find(|command| command.id == act.command) else { return self.opening_failed(view, "This plugin has no such command now.") };
        let (_, _, env) = self.connection.shell(&self.settings);
        let request = Request::WorkspaceProgram { workspace: ws.id.clone(), argv: plugin.word(&command.id, act.agent.as_deref()), cwd: ws.folder.clone(), env };
        self.set_aside();
        let answer = self.begin_opening(view, command.name.clone(), false);
        self.opening_for(&request);
        if self.requests.send((request, Some(Asker::Opened(answer)))).is_err() {
            self.opening_failed(view, "Could not open terminal.");
        }
    }
}
