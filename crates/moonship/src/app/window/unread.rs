//! Mark as Unread, in a row's menu, for several rows and by its key: a
//! conversation at rest waits to be looked at again, as an answer nobody read
//! does. And back.
use super::menu::{Menu, Offer};
use super::tidying::rows_item;
use super::*;
use crate::app::sidebar::{Action, How};
use crate::app::tidy;
use crate::rows::Row;

/// A conversation a row stands for, and whether it is unread.
struct AtRest {
    row: (String, Row),
    id: u32,
    unread: bool,
}

impl Viewer {
    /// The conversations of `rows` that rest, on computers that can mark them.
    fn at_rest(&self, rows: &[(String, Row)]) -> Vec<AtRest> {
        let one = |row: &(String, Row)| {
            let id = self.bar.as_ref()?.conversation_of(&row.0, &row.1)?;
            let unread = self.list_named(&row.0).filter(|bar| bar.tells_said())?.unread(id)?;
            Some(AtRest { row: row.clone(), id, unread })
        };
        rows.iter().filter_map(one).collect()
    }

    /// Its item in the menu of a row, or of the rows chosen: those of them
    /// that rest, which are named by their number where there are others.
    /// Where all of these are unread, the way back.
    pub(super) fn unread_item(&self, menu: &mut Menu, rows: &[(String, Row)]) {
        let there = self.at_rest(rows);
        if there.is_empty() {
            return;
        }
        let read = there.iter().all(|one| one.unread);
        let word = if read { "as Read" } else { "as Unread" };
        let these: Vec<_> = there.into_iter().map(|one| one.row).collect();
        if these.len() == 1 && rows.len() > 1 {
            return menu.add(format!("Mark 1 Row {word}"), Offer::List(Action::Put { rows: these, how: How::Unread(!read) }));
        }
        rows_item(menu, &these, ("Mark", word, How::Unread(!read)), Some(Command::MarkUnread));
    }

    /// Marks those of `rows` that rest. One that is in front stays unread
    /// under the eyes of who marked it, until it is opened again.
    pub(super) fn mark_unread(&mut self, view: View, rows: &[(String, Row)], unread: bool) {
        let mut asks = Vec::new();
        for AtRest { row: (computer, _), id, .. } in self.at_rest(rows).into_iter().filter(|one| one.unread != unread) {
            let Some(route) = self.route_of(&computer) else { continue };
            if self.connection.same(&route)
                && let Some(bar) = self.bar.as_mut().filter(|bar| bar.focus() == Some(id))
            {
                bar.hold_unread(unread.then_some(id));
            }
            asks.push((route, if unread { crate::rows::unseen(id) } else { vec!["seen".to_owned(), id.to_string()] }));
        }
        if let Some(bar) = &mut self.bar {
            bar.let_go();
        }
        if !asks.is_empty() {
            self.tidying.awaits(tidy::send(asks, view.waker()));
        }
        view.request_frame();
    }

    /// The same by its key: of the rows chosen, or of the conversation in
    /// front, also where its row is its branch's.
    pub(super) fn mark_unread_here(&mut self, view: View) {
        let front = self.bar.as_ref().and_then(|bar| Some(bar.root(bar.focus()?))).map(|id| vec![(self.connection.name().to_owned(), Row::Terminal(id))]);
        let picks = self.bar.as_ref().map(|bar| bar.picks().to_vec()).filter(|picks| !picks.is_empty());
        let rows = picks.or(front).unwrap_or_default();
        let there = self.at_rest(&rows);
        if there.is_empty() {
            let before = rows.iter().find(|(computer, _)| self.list_named(computer).is_some_and(|bar| !bar.tells_said()));
            let why = match before {
                Some((computer, _)) if computer != "local" => format!("{computer} runs a Moonship before 0.51, which cannot do this."),
                Some(_) => "What runs here is a Moonship before 0.51, which cannot do this.".to_owned(),
                None => crate::rows::NOT_AT_REST.to_owned(),
            };
            return self.toast_failed(view, why);
        }
        let unread = !there.iter().all(|one| one.unread);
        self.mark_unread(view, &rows, unread);
    }
}
