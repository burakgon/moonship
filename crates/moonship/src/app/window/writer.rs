//! The agent that writes a commit message or a pull request for the
//! person: who it is for a workspace, the button beside the commit
//! message, and what it wrote, taken into the field.
use super::*;
use crate::agents::Agent;
use crate::app::new_tab::Profile;
use crate::app::writer::{Button, Kind, Writer, Writing, Written, tip};

impl Viewer {
    /// Who writes for workspace `id` of the computer in front: the profile
    /// Settings names, where that computer has it; else the one its agent
    /// runs as, as far as the computer tells; else the one its project
    /// started last with; else the first whose agent can. None where no
    /// agent of that computer writes without a conversation, or where the
    /// computer is from before 0.29.
    pub(super) fn writer_of(&self, connection: &Connection, id: &str) -> Option<Writer> {
        let bar = self.bar.as_ref()?;
        let projects = &bar.projects;
        if !projects.pulls || !connection.same(&self.connection) {
            return None;
        }
        let profiles = projects.profiles.as_deref()?;
        let writes = |profile: &&Profile| crate::projects::writer::writes(profile.agent);
        let named = |name: &str| profiles.iter().filter(writes).find(|profile| profile.id == name);
        let ws = projects.row_of(id)?;
        let usual = projects.opens_on(Some(ws)).and_then(|id| named(&id));
        let running = ws.terminals.iter().find_map(|&terminal| bar.terminal_facts(terminal).and_then(|facts| Agent::named(facts.app())));
        let own = running.and_then(|agent| usual.filter(|profile| profile.agent == agent).or_else(|| profiles.iter().filter(writes).find(|profile| profile.agent == agent)));
        let chosen = Some(self.settings.writer.as_str()).filter(|name| !name.is_empty()).and_then(named);
        let profile = chosen.or(own).or(usual).or_else(|| profiles.iter().find(writes))?;
        Some(Writer { profile: profile.id.clone(), title: profile.title.clone() })
    }

    /// The button beside the commit message of the workspace in front.
    pub(super) fn commit_writer(&self) -> Option<Button> {
        let (connection, id, _) = self.shipping.to_write()?;
        let writer = self.writer_of(&connection, &id)?;
        let writing = self.commit_writing.iter().any(|writing| writing.is(&connection, &id));
        Some(Button { by: writer.title, writing })
    }

    /// The button was pressed: the agent writes the message of the files
    /// chosen, or stops writing it. What is written for a commit elsewhere
    /// goes on.
    pub(super) fn write_commit(&mut self, view: View) {
        let Some((connection, id, files)) = self.shipping.to_write() else { return };
        if let Some(writing) = self.commit_writing.iter().find(|writing| writing.is(&connection, &id)) {
            return writing.stop();
        }
        let writer = self.writer_of(&connection, &id);
        self.write_for(view, connection, id, files, writer);
    }

    /// The agent writes a message for the repository of this id. Where none
    /// can, the message is the person's to write, and is asked for.
    fn write_for(&mut self, view: View, connection: Connection, id: String, files: Vec<String>, writer: Option<Writer>) {
        let started = match writer {
            Some(writer) => Writing::start(view, connection.clone(), id.clone(), Kind::Commit, &writer, files, self.settings.git.told()).ok_or("This computer has no room for another task right now."),
            None => Err("Write a commit message first."),
        };
        match started {
            Ok(writing) => self.commit_writing.push(writing),
            Err(reason) => self.shipping.written(&connection, &id, Err(reason.into())),
        }
        view.request_frame();
    }

    /// A commit in several repositories came to one without a message.
    pub(super) fn write_for_all(&mut self, view: View) {
        if let Some((connection, id, writer)) = self.shipping.wants_words()
            && !self.commit_writing.iter().any(|writing| writing.is(&connection, &id))
        {
            self.write_for(view, connection, id, Vec::new(), writer);
        }
    }

    /// Takes what the agent wrote into the field it was asked for.
    pub(super) fn tend_writer(&mut self, view: View) {
        while let Some((at, written)) = self.commit_writing.iter().enumerate().find_map(|(at, writing)| Some((at, writing.poll()?))) {
            let Writing { connection, id, .. } = self.commit_writing.remove(at);
            let written = written.map(|written| match written {
                Written::Message(message) => message,
                Written::Pull { title, body } => format!("{title}\n\n{body}"),
            });
            self.shipping.written(&connection, &id, written);
            view.request_frame();
        }
        // The card of a pull request learns who writes for it.
        if let Some(card) = &self.pull_request {
            let writer = self.writer_of(&card.connection, &card.id);
            if let Some(card) = &mut self.pull_request {
                card.writer = writer;
            }
        }
    }

    /// While the agent writes the message, the field takes no keys and Esc
    /// stops it; the pointer over the button says what it does.
    pub(super) fn writer_input(&mut self, view: View, event: &Event) -> bool {
        let Some(area) = self.changes_area() else { return false };
        let look = self.seeing(area);
        let Some(button) = look.writer.clone() else { return false };
        let place = self.shipping.write_button(&look, &self.theme);
        match event {
            Event::Mouse(mouse) if mouse.kind == MouseKind::Moved => {
                let over = place.is_some_and(|rect| rect.contains(mouse.x, mouse.y));
                if over {
                    view.tool_tip(Some(&tip(&button, Kind::Commit, self.shipping.why_not_write())));
                    self.writer_tip = true;
                } else if self.writer_tip {
                    view.tool_tip(None);
                    self.writer_tip = false;
                }
                false
            }
            Event::Key(key) if button.writing && key.kind == Some(KeyKind::Down) && self.shipping.typing() => {
                if key.code == 0x35 && !key.repeat {
                    self.write_commit(view);
                }
                true
            }
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } if button.writing && self.shipping.typing() => true,
            _ => false,
        }
    }

    /// What Settings offers to write commit messages and pull requests:
    /// the workspace's own agent, or a profile of this computer whose
    /// agent writes without a conversation.
    pub(super) fn writer_choices(&self) -> Vec<(String, bool, &'static str, String)> {
        let chosen = self.settings.writer.as_str();
        let mut choices = vec![("The Workspace’s Agent".to_owned(), chosen.is_empty(), "writer", String::new())];
        let profiles = self.bar.as_ref().filter(|_| !self.connection.remote()).and_then(|bar| bar.projects.profiles.clone()).unwrap_or_default();
        for profile in profiles.iter().filter(|profile| crate::projects::writer::writes(profile.agent)) {
            choices.push((profile.title.clone(), profile.id == chosen, "writer", profile.id.clone()));
        }
        // One named that this computer has no more stays, to be seen.
        if !chosen.is_empty() && !choices.iter().any(|(_, on, ..)| *on) {
            choices.push((chosen.to_owned(), true, "writer", chosen.to_owned()));
        }
        choices
    }
}
