//! Starts that wait in a Terminal, as one whose repository is still being
//! cloned (`projects::begin`, 0.50): their program is opened in the row that
//! the project is going to have, and once nothing is awaited any more that
//! very Terminal is what the start gets, as any other gets one of its own.
use super::*;
use crate::projects::begin::{coming, place};

/// A connection of a start's own program, which gives it its place: what it
/// asks for a start goes into the Terminal that it runs in.
#[derive(Default)]
pub(super) struct Placing {
    terminal: u32,
    /// What is to stand there next.
    next: Option<Next>,
}

struct Next {
    folder: String,
    program: String,
    argv: Vec<String>,
    env: Vec<(String, String)>,
    /// As the layout calls it, and the profile it is started through with
    /// what that was told.
    name: String,
    profile: Option<(String, String)>,
}

impl Core {
    /// Answers `args` where they are a start's that waits.
    pub(super) fn begin_request(&mut self, client: RawFd, args: &[&str]) -> Option<Result<Reply, String>> {
        let text = |text: String| Reply::Text { text };
        Some(match args {
            ["begin-open", key] => self.open_waiting(key).map(|terminal| text(terminal.to_string())),
            ["begin-here", key] => self.places(client, key).map(|()| text(String::new())),
            ["begin-go"] => self.goes_on_there(client).map(text),
            ["begin-add", id, folder] => self.with_room(&[id], |projects, _| projects.save_folder_as(Some(id), folder)).map(text),
            ["begin-tab", id, agent, executable, after @ ..] => self.one_more_of(client, id, agent, executable, after).map(text),
            ["begin-over", id] => self.clone_over(id).map(|()| text(String::new())),
            // Of two notes at most: the folder, and the branch in it.
            ["begin-says", note] if self.firsts.get(&client).is_none_or(|said| said.len() < 2) => {
                self.firsts.entry(client).or_default().push((*note).to_owned());
                Ok(text(String::new()))
            }
            _ => return None,
        })
    }

    /// A start with nothing that tells it from another: one more Terminal of
    /// the project's own row, as a tab opened there by hand.
    fn one_more_of(&mut self, client: RawFd, id: &str, agent: &str, executable: &str, after: &[&str]) -> Result<String, String> {
        let (task, choice) = crate::projects::first_after(after).ok_or(crate::projects::CHECK)?;
        let program = projects::startup(agent, executable, task, &choice)?;
        let terminal = self.open_workspace(client, id, program)?;
        self.note_tab(terminal, projects::started(agent));
        Ok(format!(r#"{{"version":1,"terminal":{terminal}}}"#))
    }

    /// Opens the program that waits with the start `key`.
    fn open_waiting(&mut self, key: &str) -> Result<u32, String> {
        let seat = place::seat(key).ok_or(crate::projects::CHECK)?;
        let exe = self.exe.to_str().ok_or("Use a UTF-8 executable path")?.to_owned();
        let (_, env) = projects::startup("", "", None, &Default::default())?;
        let through = (!seat.profile.is_empty()).then(|| crate::profiles::Through::plain(&seat.profile));
        let terminal = self
            .open_in(&[exe, "chat".into(), "--begin".into(), key.into()], &seat.folder, &env, None, Some(&seat.row), through)
            .map_err(|_| "Cannot open a Terminal for it. Check the settings on this computer.")?;
        self.keep_layout_now();
        Ok(terminal)
    }

    /// What `client` asks for from now on goes into the Terminal it runs in:
    /// of the start `key` alone, which waits there.
    fn places(&mut self, client: RawFd, key: &str) -> Result<(), String> {
        let terminal = self.who_asks(client).terminal().filter(|terminal| place::seat(key).is_some_and(|seat| seat.terminal == *terminal));
        self.placing.insert(client, Placing { terminal: terminal.ok_or("This start waits in another Terminal.")?, next: None });
        Ok(())
    }

    /// The start that `client` gave its place has the row `id`: what would be
    /// opened there in a Terminal of its own is readied for the one it waits
    /// in. None where the client places none.
    pub(super) fn stand_there(&mut self, client: RawFd, id: &str, folder: &str, argv: &[String], env: &[String]) -> Option<io::Result<u32>> {
        let terminal = self.placing.get(&client)?.terminal;
        let next = self.next_there(terminal, id, folder, argv, env);
        Some(next.map(|next| {
            self.layout.workspaces.insert(terminal, id.to_owned());
            self.layout.set_folder(terminal, folder.to_owned());
            self.wrote_there(terminal);
            self.projects.changed();
            self.changed.insert(terminal);
            self.placing.insert(client, Placing { terminal, next: Some(next) });
            terminal
        }))
    }

    fn next_there(&mut self, terminal: u32, id: &str, folder: &str, argv: &[String], env: &[String]) -> io::Result<Next> {
        let profile = crate::profiles::read().start(argv, None, "").map_err(io::Error::other)?;
        let argv = profile.as_ref().map_or(argv, |start| &start.argv[..]);
        let exe = self.exe.to_str().ok_or_else(|| io::Error::other("Use a UTF-8 executable path"))?.to_owned();
        let chat = crate::chat::program_of(&exe, argv).transpose().map_err(io::Error::other)?;
        let argv = chat.as_deref().unwrap_or(argv);
        let token = self.layout.token(terminal).map(str::to_owned);
        let (path, start, mut env) = self.ready(terminal, token.as_deref(), &Called { argv, chat: chat.is_some(), profile: profile.as_ref(), cwd: folder, workspace: Some(id), env })?;
        if let Some(first) = self.projects.ports(id) {
            crate::projects::ports::tell(&mut env, first);
        }
        let name = argv.first().and_then(|name| Path::new(name).file_name()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Next {
            folder: folder.to_owned(),
            program: path.to_str().ok_or_else(|| io::Error::other("path is not UTF-8"))?.to_owned(),
            argv: start,
            env,
            name,
            profile: profile.map(|start| (start.id, start.extras)),
        })
    }

    /// Tells the start's program what is to stand in its Terminal, once: from
    /// here on that Terminal is of what it says.
    fn goes_on_there(&mut self, client: RawFd) -> Result<String, String> {
        let Placing { terminal, next } = self.placing.remove(&client).unwrap_or_default();
        let next = next.ok_or("This start has no place yet.")?;
        self.layout.set_program(terminal, next.name);
        if let Some((profile, extras)) = next.profile {
            self.layout.set_profile(terminal, profile, extras);
        }
        self.changed.insert(terminal);
        self.keep_layout_now();
        let all = |words: &mut dyn Iterator<Item = String>| words.map(|word| crate::json::quoted(&word)).collect::<Vec<_>>().join(",");
        Ok(format!(
            r#"{{"folder":{},"program":{},"argv":[{}],"env":[{}]}}"#,
            crate::json::quoted(&next.folder),
            crate::json::quoted(&next.program),
            all(&mut next.argv.into_iter()),
            all(&mut next.env.into_iter().map(|(name, value)| format!("{name}={value}")))
        ))
    }

    /// The clone `id` did not come to its end: what waited for it in a
    /// Terminal closes, and where it failed the person hears of it, wherever
    /// they are.
    fn clone_over(&mut self, id: &str) -> Result<(), String> {
        let over = coming::over(id).ok_or(crate::projects::CHECK)?;
        if !self.projects.contains(id) {
            let waiting: Vec<u32> = self.layout.workspaces.iter().filter(|(_, row)| *row == id).map(|(&terminal, _)| terminal).collect();
            for terminal in waiting {
                self.close(terminal);
            }
        }
        if !over.why.is_empty() {
            let new = crate::notifications::New::new(crate::notifications::Kind::Failed, format!("Couldn’t clone {}", over.name));
            self.notify(new.body(over.why).workspace(id).key(format!("clone-{id}")));
        }
        self.projects.changed();
        Ok(())
    }

    /// The row that Terminal's workspace `id` is now: one that is still on its
    /// way to this computer is none of the list yet, and is it all the same.
    pub(super) fn row_now(&self, id: &str) -> Option<String> {
        self.projects.row_now(id).or_else(|| coming::ids().into_iter().find(|coming| coming == id))
    }
}
