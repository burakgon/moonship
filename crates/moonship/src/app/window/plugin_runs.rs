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

impl Viewer {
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

    /// Search chose a command of a Plugin.
    pub(super) fn run_plugin_found(&mut self, view: View, workspace: &str, plugin: &str, command: &str) {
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
