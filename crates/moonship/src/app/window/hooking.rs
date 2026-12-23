//! The question about Claude Code's hook and mod, which comes once by
//! itself, and the one about setting up the agents, which the user asks for.
use super::*;
use crate::app::hook_card::HookCard;
use crate::claude::mods;

impl Viewer {
    /// Asks, once for each, whether to add Moonship's hook to Claude Code's
    /// settings and its mod to what it loads, when Claude Code is there
    /// without them and no other card shows: once the Core has told the
    /// Sidebar, which only the App's own window has. A hook seen there needs
    /// no asking ever after.
    pub(super) fn ask_about_hook(&mut self) {
        if self.confirmation.is_some() || self.screen.is_some() || self.hooking.is_some() || claude::asked() && !mods::unasked() {
            return;
        }
        let hook = match claude::state() {
            _ if claude::asked() => None,
            Some((claude::State::NotInstalled | claude::State::Unreadable, path)) => Some((from_home(&path), claude::COMMAND)),
            Some((claude::State::Installed, _)) => {
                claude::answered("installed");
                None
            }
            _ => None,
        };
        // No Claude Code here, nothing to ask.
        let there = claude::state().is_some_and(|(state, _)| state != claude::State::NotFound);
        let folder = mods::folder().filter(|_| there && mods::unasked()).map(|folder| from_home(&folder));
        if hook.is_some() || folder.is_some() {
            self.hooking = Some(HookCard::new(hook, folder));
        }
    }

    /// Asks whether to set up the agents on this computer, as the user
    /// asked to: showing what `moonship skill setup` would change. With
    /// nothing to change, the card tells so, and what is in the way. The
    /// one about Claude Code's hook and mod gives way to it, answered no.
    pub(super) fn ask_about_agents(&mut self, view: View) {
        self.put_away_hook(view);
        self.hooking = Some(match agents::carry_out(&[], true, true, false) {
            Ok(report) if report.rows.iter().any(|row| row.changes) => {
                let found: Vec<_> = if report.found { agents::AGENTS.into_iter().filter(|agent| agent.found()).map(|agent| agent.title()).collect() } else { Vec::new() };
                let files = report.rows.iter().filter(|row| row.changes).map(|row| (row.part, from_home(&row.path))).collect();
                HookCard::agents(&found, files)
            }
            done => set_up(done),
        });
        view.request_frame();
    }

    /// Does what the card asks about, as the user said to. Adds Claude
    /// Code's hook, the mod, or both, and puts the card away; or keeps it,
    /// telling why one could not be added. Sets up the agents, and tells
    /// what that did.
    fn add_hook(&mut self, view: View) {
        let Some(card) = &mut self.hooking else { return };
        if card.of_agents() {
            *card = set_up(agents::carry_out(&[], true, false, false));
            // The settings' row says what is set up now.
            if let Some(screen) = &mut self.screen {
                screen.read_skill(view.waker());
            }
        } else {
            let (hook, mods_too) = card.asks();
            let hook = hook.then(|| {
                claude::answered("yes");
                claude::change(true).err()
            });
            let mods = mods_too.then(|| {
                mods::answered("yes");
                mods::folder().map_or(Err("there is no home folder".into()), |folder| mods::put(&folder)).err()
            });
            match (hook.flatten(), mods.flatten()) {
                (None, None) => self.hooking = None,
                (hook, mods) => card.fail(hook, mods),
            }
        }
        view.request_frame();
    }

    /// Puts away the card that asks about Claude Code's hook and mod, or
    /// about the agents: what it asked answered no, unless the user said to
    /// add it.
    pub(super) fn put_away_hook(&mut self, view: View) {
        if let Some(card) = self.hooking.take() {
            let (hook, mods) = card.asks();
            if hook {
                claude::answered("no");
            }
            if mods {
                mods::answered("no");
            }
            native::set_pointer(Pointer::Arrow);
            view.request_frame();
        }
    }

    /// Every event for what is in front, while the card shows: nothing
    /// typed goes past it, a click beside it or a command puts it away.
    pub(super) fn hook_input(&mut self, view: View, event: &Event) -> bool {
        let Some(card) = &mut self.hooking else { return false };
        let (size, scale) = (self.size, self.glyphs.scale);
        match event {
            // A history is never emptied out of sight.
            Event::Command(number) if Command::numbered(*number) == Some(Command::ClearScrollback) => return true,
            Event::Command(number) => {
                let command = Command::numbered(*number);
                self.put_away_hook(view);
                // Close closes what is in front, as ⌘W closes a sheet.
                return matches!(command, Some(Command::CloseTerminal));
            }
            Event::Mouse(mouse) if mouse.kind == MouseKind::Down && !card.question.inside(mouse.x, mouse.y, size, scale) => {
                self.put_away_hook(view);
                return true;
            }
            Event::Key(_) | Event::Mouse(_) | Event::Left => {}
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Drop { .. } | Event::Scroll(_) | Event::Copy => {
                if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
                    reply_text("");
                }
                return true;
            }
            _ => return false,
        }
        let answer = card.question.input(event, size, scale);
        view.request_frame();
        match answer {
            Some(answer) if card.does(answer) => self.add_hook(view),
            Some(_) => self.put_away_hook(view),
            None => {}
        }
        true
    }
}

/// The card that tells what setting up the agents did, or with nothing
/// to change what stands: why what could not be done could not be, the
/// file as the user would write it; then what the user is to know.
fn set_up(done: Result<agents::Report, String>) -> HookCard {
    match done {
        Ok(report) => {
            let failed = report.rows.iter().filter_map(|row| Some(format!("cannot change {}: {}", from_home(&row.path), row.problem.as_ref()?)));
            let beside: Vec<_> = report.rows.iter().map(|row| row.part).collect();
            HookCard::set_up(failed.collect(), report.notes, report.found, &beside)
        }
        Err(why) => HookCard::set_up(vec![why], Vec::new(), true, &[]),
    }
}

/// A path as the user would write it: from `~` in their home folder.
fn from_home(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute() && home.parent().is_some());
    match home.as_deref().and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if !rest.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}
