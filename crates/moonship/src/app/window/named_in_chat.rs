//! What stands beside a chat, named in its message as an `@` names it (0.53):
//! a file or a folder of Files and a pull request of the list, by Add to Chat
//! in their menus; and a conversation dragged by its row or its tab into the
//! field.
use super::*;
use crate::app::card::{self, tint};
use crate::app::projects::way;
use crate::app::talk::{mentions, pills::Talked};
use std::fmt::Write as _;

const NONE_HERE: &str = "No chat in this workspace to add it to. Open an agent as a chat first.";

/// A row of a conversation that is held, and where it is dragged to once it
/// left its place.
pub(super) struct Carried {
    computer: String,
    id: u32,
    from: (f64, f64),
    at: Option<(f64, f64)>,
}

impl Viewer {
    /// The way to `path`, one of `folder`, as the chat beside Terminal `near`
    /// has it: where files go by repository, from the folder its agent works
    /// in, for the path alone can be another's.
    pub(super) fn path_for_chat(&self, near: u32, folder: &str, path: String) -> String {
        let Some(bar) = &self.bar else { return path };
        let agents = self.chat_beside(near).and_then(|chat| bar.works_in(chat));
        let way = agents.filter(|_| bar.projects.workspace(near).is_some_and(|ws| ws.by_repository())).map(|agents| way(agents, folder));
        match way.filter(|way| !way.is_empty()) {
            Some(way) if path.is_empty() => way,
            Some(way) => format!("{way}/{path}"),
            None => path,
        }
    }

    /// Names files or folders, each by the folder it is in and its path
    /// there, in the message of the chat beside Terminal `near`.
    pub(super) fn name_files(&mut self, view: View, near: u32, files: Vec<(String, String)>) {
        let paths = files.into_iter().map(|(folder, path)| self.path_for_chat(near, &folder, path));
        let words = paths.filter(|path| !path.is_empty()).map(|path| mentions::at(&path)).collect::<Vec<_>>().join(" ");
        let Some(target) = self.chat_beside(near).filter(|_| !words.is_empty()) else { return self.tell_failure(view, NONE_HERE) };
        self.name_in_front(view, target, &words);
    }

    /// Puts a pull request's address into the message of the chat of its
    /// project looked at last, else of the one in front.
    pub(super) fn name_pull(&mut self, view: View, row: &super::super::pulls_page::Row) {
        let Some(bar) = &self.bar else { return };
        let route = &self.connection;
        let mut here: Vec<u32> = if row.place.computer == route.name() {
            let of = |ws: &&crate::app::projects::Workspace| ws.branches().any(|(_, root, _)| root == row.place.root);
            bar.projects.workspaces.iter().filter(of).flat_map(|ws| bar.open_in(ws)).collect()
        } else {
            vec![]
        };
        bar.projects.latest_first(&mut here);
        let target = here.into_iter().chain(bar.terminal_in_front()).find(|&id| self.talks.shows(route, bar, id) == Some(true));
        let Some(target) = target else { return self.tell_failure(view, NONE_HERE) };
        self.close_pulls_page(view);
        self.name_in_front(view, target, &row.url);
    }

    /// Brings the chat of `target` in front with the keys, and puts the words
    /// where one types in it.
    fn name_in_front(&mut self, view: View, target: u32, words: &str) {
        if self.panes.get(self.focused).is_none_or(|pane| pane.id != target) || self.files.as_ref().is_some_and(|file| !file.terminal_focus) {
            self.set_aside();
            self.leave_document();
            self.look_at(view, target);
        }
        self.explorer.focused = false;
        self.talks.name_in(&self.connection, target, words);
        view.request_frame();
    }

    /// The row of a conversation is pressed: it can be dragged into a
    /// message.
    pub(super) fn carry_row(&mut self, at: (f64, f64)) {
        self.carried_row = self.bar.as_ref().and_then(|bar| bar.conversation_at(at.0, at.1)).map(|(computer, id)| Carried { computer, id, from: at, at: None });
    }

    /// The pointer that holds a row went on.
    pub(super) fn carry_on_row(&mut self, view: View, to: (f64, f64)) {
        let far = DRAG * self.glyphs.scale;
        if let Some(row) = &mut self.carried_row
            && (row.at.is_some() || (to.0 - row.from.0).hypot(to.1 - row.from.1) >= far)
        {
            row.at = Some(to);
            view.request_frame();
        }
    }

    /// The pointer let the row go: into the field it is over, or nowhere.
    /// Whether it was dragged.
    pub(super) fn drop_row(&mut self, view: View, at: (f64, f64)) -> bool {
        let Some(row) = self.carried_row.take().filter(|row| row.at.is_some()) else { return false };
        view.request_frame();
        if let Some(target) = self.field_under(at) {
            self.name_talk(view, &row.computer, row.id, target);
        }
        true
    }

    /// The chat whose field is at a point.
    pub(super) fn field_under(&self, at: (f64, f64)) -> Option<u32> {
        let bar = self.bar.as_ref().filter(|bar| !bar.owns(at.0) && !self.chrome_blocked() && !self.starting.writing())?;
        self.talks.field_under(&self.connection, bar, at)
    }

    /// The same for a tab that is dragged, where it is one of a conversation
    /// and not the chat's own.
    pub(super) fn field_for_tab(&self, id: u32, at: (f64, f64)) -> Option<u32> {
        let talks = self.bar.as_ref().is_some_and(|bar| bar.agent_in(id).is_some());
        self.field_under(at).filter(|&target| talks && target != id)
    }

    /// Names the conversation of Terminal `id` on a computer in the message
    /// of the chat of `target`, as an `@` names it.
    pub(super) fn name_talk(&mut self, view: View, computer: &str, id: u32, target: u32) {
        let here = self.connection.name();
        if computer == here && id == target {
            return self.tell_failure(view, "A message cannot name the conversation it is written in.");
        }
        let talked = self.pull_bars().find(|(route, ..)| route.name() == computer).and_then(|(route, bar, _)| {
            // One that runs as a chat of its own is known to its computer.
            let session = bar.talks().iter().find(|(of, _)| *of == id).map(|(_, session)| session.clone());
            let agent = bar.agent_in(id)?.chat_name().to_owned();
            let talked = Talked { name: bar.name(id).into_owned(), on: (computer != here).then(|| computer.to_owned()), agent, session: session.unwrap_or_default() };
            Some((route.clone(), talked))
        });
        let Some((route, talked)) = talked else { return self.tell_failure(view, "This conversation cannot be read by another agent yet.") };
        self.look_at(view, target);
        if talked.session.is_empty() {
            return self.name_once_told(view, route, id, talked, target);
        }
        self.talks.name_in(&self.connection, target, &talked.words());
        view.request_frame();
    }

    /// The row's name at the pointer that carries it, and the field that
    /// would take it.
    pub(super) fn draw_carried_row(&self, marks: &mut Vec<Mark<'_>>) {
        let scale = self.glyphs.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let mut p = card::Paint { marks, scale };
        let tab = || self.bar.as_ref().and_then(Bar::drag_place).filter(|_| matches!(self.pressed, Some(Pressed::Tab { dragged: true, .. })));
        let (at, row) = match &self.carried_row {
            Some(Carried { at: Some(at), computer, id, .. }) => (*at, Some((computer, *id))),
            _ => match tab() {
                Some(at) => (at, None),
                None => return,
            },
        };
        let takes = match (row, self.pressed) {
            (None, Some(Pressed::Tab { id, .. })) => self.field_for_tab(id, at),
            _ => self.field_under(at),
        };
        if let Some(field) = takes.and_then(|id| self.talks.field_card(&self.connection, id)) {
            p.marks.push(Mark::Edge { x: field.x, y: field.y, width: field.width as u16, height: field.height as u16, radius: px(18.) as u16, line: px(2.) as u16, color: tint(self.theme.accent(), 0xff) });
        }
        let Some((computer, id)) = row else { return };
        let Some(name) = self.pull_bars().find(|(route, ..)| route.name() == computer).map(|(_, bar, _)| bar.name(id).into_owned()) else { return };
        let width = px(Style::Entry.wide(&name) + 24.).min(px(240.));
        let r = Rect { x: at.0 as i32 + px(10.), y: at.1 as i32 + px(8.), width, height: px(28.) };
        card::small(r, 8., scale, &self.theme, p.marks);
        p.text(Rect { x: r.x + px(12.), width: r.width - px(24.), ..r }, &name, Style::Entry, Align::Start, self.theme.chrome.label);
    }

    pub(super) fn describe_carried_row(&self, out: &mut String) {
        if let Some(Carried { at: Some((x, y)), id, .. }) = &self.carried_row {
            let _ = writeln!(out, "row-carried {} {} 0 0 {id}{}", *x as i32, *y as i32, if self.field_under((*x, *y)).is_some() { " into the message" } else { "" });
        }
    }
}
