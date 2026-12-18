//! A client chooses a program by name on the target computer. No shell
//! string, environment or arbitrary working directory crosses the bridge.
use super::*;
use crate::launch::Tab;

impl Core {
    pub(super) fn agent_tab(&mut self, client: RawFd, tab: Tab) -> Result<u32, String> {
        if sys::peer_pid(client).is_none_or(|p| self.owner_of(p as Pid).is_some()) {
            return Err("Open a new agent tab from a Moonship window.".into());
        }
        if let Some(id) = self.layout.launches.lookup(&tab)? {
            return self.live(id).then_some(id).ok_or_else(|| {
                "The original tab has closed. Open a new tab to start again.".into()
            });
        }
        if !self.live(tab.parent)
            || self.layout.folder(tab.parent) != Some(tab.folder.as_str())
            || sys::folder(self.terminals[&tab.parent].pid).as_deref() != Some(tab.folder.as_str())
        {
            return Err(
                "The source terminal or its folder changed. Open New Agent Tab again.".into(),
            );
        }
        let agent = tab.agent;
        if agent.program().is_none() {
            return Err(format!("Install {} on this computer first.", agent.title()));
        }
        let mut args = vec![
            self.exe
                .to_str()
                .ok_or("Use a UTF-8 executable path")?
                .to_string(),
        ];
        args.extend(tab.options.args(agent));
        let (_, _, mut env) = crate::cli::local_shell(&crate::settings::Settings::default());
        env.retain(|pair| {
            pair.split_once('=').is_some_and(|(name, _)| {
                !name.starts_with("SSH_") && !name.starts_with("MOONSHIP_") && !foreign(name)
            })
        });
        // A sibling tab has no layout parent. Keep the validated opener's
        // workspace even when another card uses the same working directory.
        let workspace = self.layout.workspaces.get(&tab.parent).cloned();
        // As a Helper: in its opener's home where that is the same agent's.
        let through = crate::profiles::read().alone(agent, self.layout.profile(tab.parent)).map(crate::profiles::Profile::id);
        let id = self
            .open_in(&args, &tab.folder, &env, None, workspace.as_deref(), through.as_deref().map(crate::profiles::Through::plain))
            .map_err(|e| e.to_string())?;
        self.layout.set_program(id, agent.name().into());
        self.layout.launches.record(&tab, id);
        self.keep_layout_now();
        self.note_tab(id, Some(through.unwrap_or_else(|| agent.name().to_owned())));
        Ok(id)
    }
}
