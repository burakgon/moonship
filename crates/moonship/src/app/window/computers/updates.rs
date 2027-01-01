//! Moonship on the other computers, brought up to date with one press
//! (ADR-0020): which of them it is offered for, how those that are updated
//! together stand, and what the Sidebar says of both.
use super::*;
use crate::app::computers::{Others, behind};
use crate::store::New;
use std::path::PathBuf;

/// How long the connected computers with an older Moonship stay the same
/// ones before the Sidebar offers to update them: at a start the links come
/// one after another, and one that broke for a moment is back by then.
const SETTLES: Duration = Duration::from_secs(3);
/// How long it says that they are updated.
const TOLD: Duration = Duration::from_secs(6);

#[derive(Default)]
pub(super) struct Updates {
    /// Those that are updated together: each that was asked for while another
    /// still went on, and once it is through whether it has it now.
    round: Vec<(String, Option<bool>)>,
    /// When the last of them was through.
    over: Option<Instant>,
    /// Those that are behind, and since when they are the same ones.
    behind: Option<(Vec<String>, Instant)>,
    offered: Vec<String>,
    /// Whether the person put the offer away for this version: read once.
    away: Option<bool>,
}

impl Updates {
    /// One is updated: beside those that go already, or as the first anew.
    pub(super) fn began(&mut self, name: &str) {
        if self.round.iter().all(|(_, has)| has.is_some()) {
            self.round.clear();
        }
        self.round.retain(|(other, _)| other != name);
        self.round.push((name.to_owned(), None));
    }

    /// One is through: whether it has it now. None where nobody can say so
    /// yet, or a person stopped it: then it was none of them.
    /// One that got its first Moonship is none of them either.
    pub(super) fn ended(&mut self, name: &str, has: Option<bool>) {
        let Some(at) = self.round.iter().position(|(other, _)| other == name) else { return };
        match has {
            Some(_) => self.round[at].1 = has,
            None => drop(self.round.remove(at)),
        }
        self.over = Some(Instant::now());
    }

    /// Whether `name` is told as one that was not updated.
    pub(super) fn refused(&self, name: &str) -> bool {
        self.round.iter().any(|(other, has)| other == name && *has == Some(false))
    }
}

/// Where the version is kept that the person wants no more offers of.
fn put_away() -> Option<PathBuf> {
    crate::app::kept::place("computers-put-away")
}

/// Keeps that it is this one.
fn keep_away() {
    if let Some(path) = put_away()
        && let Err(reason) = crate::app::kept::store(path).change(|_| true, |_| Ok((New::Bytes(version!().into()), ())))
    {
        eprintln!("moonship: {reason}");
    }
}

impl Fleet {
    /// Whether Moonship on `name` was brought up to date just now.
    pub(in crate::app::window) fn brought(&self, name: &str) -> bool {
        self.updates.over.is_some_and(|over| over.elapsed() < TOLD) && self.updates.round.iter().any(|(other, has)| other == name && *has == Some(true))
    }

    /// What the Sidebar says of Moonship on the other computers. `waits`
    /// while a newer one for this computer is to come first.
    /// Those of `itself` need nobody to be brought up to date.
    fn others(&mut self, active: &Connection, waits: bool, itself: &[String], now: Instant) -> Option<Others> {
        let behind = behind(&self.machines(active));
        // Of links that are still on their way nobody knows yet.
        let coming = self.hosts.iter().any(|host| host.state == "connecting");
        let since = match &self.updates.behind {
            Some((names, since)) if *names == behind => *since,
            _ => self.updates.behind.insert((behind.clone(), now)).1,
        };
        if !coming && now.saturating_duration_since(since) >= SETTLES {
            self.updates.offered = behind;
        }
        let mut offered = std::mem::take(&mut self.updates.offered);
        offered.retain(|name| self.older(name).is_some());
        self.updates.offered = offered;
        let round = &self.updates.round;
        let names = |wanted: Option<bool>| round.iter().filter(|(_, has)| *has == wanted).map(|(name, _)| name.clone()).collect::<Vec<_>>();
        if round.iter().any(|(_, has)| has.is_none()) {
            return Some(Others::Going(round.iter().filter(|(_, has)| has.is_some()).count(), round.iter().map(|(name, _)| name.clone()).collect()));
        }
        // One that a person saw to there meanwhile is none any more.
        let refused: Vec<String> = names(Some(false)).into_iter().filter(|name| self.older(name).is_some()).collect();
        if !refused.is_empty() {
            return Some(Others::Refused(refused));
        }
        let updated = names(Some(true));
        if !updated.is_empty() && self.updates.over.is_some_and(|over| now.saturating_duration_since(over) < TOLD) {
            return Some(Others::Updated(updated));
        }
        let away = *self.updates.away.get_or_insert_with(|| put_away().and_then(|path| crate::app::kept::get(&path)).is_some_and(|version| version == version!().as_bytes()));
        let left: Vec<String> = self.updates.offered.iter().filter(|name| !itself.contains(name)).cloned().collect();
        (!waits && !away && !left.is_empty()).then_some(Others::Behind(left))
    }
}

impl Viewer {
    /// Has the Sidebar say how Moonship on the other computers stands.
    pub(in crate::app::window) fn tell_others(&mut self, view: View) {
        let waits = self.updater.as_ref().is_some_and(|updater| updater.stage().target().is_some());
        let itself: Vec<String> = behind(&self.fleet.machines(&self.connection)).into_iter().filter(|name| self.moonship_comes_itself(name)).collect();
        let others = self.fleet.others(&self.connection, waits, &itself, Instant::now());
        if let Some(card) = &mut self.computers
            && card.others != others
        {
            card.others = others.clone();
            view.request_frame();
        }
        // One line at a time: what was cut off comes first, then a newer
        // Moonship, of this computer's too.
        let lack = self.lack_set_up(Instant::now()).filter(|_| !waits);
        let cut = self.cut_told(Instant::now());
        if self.bar.as_mut().is_some_and(|bar| bar.tell_others(cut.or(others).or(lack))) {
            view.request_frame();
        }
    }

    /// Brings Moonship up to date on every connected computer that has an
    /// older one, side by side, wherever that was asked for.
    pub(in crate::app::window) fn update_computers(&mut self, view: View) {
        if !self.main() {
            return self.have_main(view, false, |main, view| main.update_computers(view));
        }
        let behind = behind(&self.fleet.machines(&self.connection));
        self.update_moonship(view, behind);
    }

    /// Brings Moonship up to date on these that are connected.
    pub(in crate::app::window) fn update_moonship(&mut self, view: View, names: Vec<String>) {
        if !self.main() {
            return self.have_main(view, false, |main, view| main.update_moonship(view, names));
        }
        let mut behind = behind(&self.fleet.machines(&self.connection));
        behind.retain(|name| names.contains(name));
        // Not connected any more since it was offered: there it says so.
        if behind.is_empty() {
            return self.open_computers(view, None);
        }
        for name in behind {
            self.fleet.run(view, name, Doing::Install);
        }
        self.tell_others(view);
        view.request_frame();
    }

    /// A press on the Sidebar's line: it updates those that it offers to, and
    /// else leads to where each says how it goes.
    pub(super) fn press_others(&mut self, view: View) {
        match self.bar.as_ref().and_then(Bar::others).cloned() {
            Some(Others::Behind(_)) => self.update_computers(view),
            Some(Others::Going(..) | Others::Updated(_)) => self.open_computers(view, None),
            Some(Others::Refused(names)) => self.open_computers(view, names.first().map(String::as_str)),
            Some(Others::Lack(_)) => self.ask_about_agents(view),
            Some(Others::Cut(_)) => self.go_on_with_all(view),
            Some(Others::Carrying(..) | Others::WentOn(_)) | None => {}
        }
    }

    /// The × of that line: nothing more is offered for this version. What is
    /// updated all the same is told still.
    pub(super) fn put_others_away(&mut self, view: View) {
        match self.bar.as_ref().and_then(Bar::others).cloned() {
            Some(Others::Lack(names)) => self.put_lack_away(view, &names),
            Some(Others::Cut(_)) => self.leave_cut(view),
            _ => {
                self.fleet.updates.round.clear();
                self.fleet.updates.away = Some(true);
                keep_away();
            }
        }
        // The pointer is on it: nobody is about to press a row.
        if let Some(bar) = &mut self.bar {
            bar.point_at(None);
        }
        self.tell_others(view);
        view.request_frame();
    }

    /// The command that does it in Search: what it is called, and what it is
    /// about. None where there is none to update.
    pub(in crate::app::window) fn search_computers(&self) -> Option<(String, String)> {
        if !self.main() {
            return None;
        }
        let behind = behind(&self.fleet.machines(&self.connection));
        let which = |names: &[String]| names.iter().map(|name| crate::app::text_field::visible(name)).collect::<Vec<_>>().join(", ");
        let about = match behind.as_slice() {
            [] => return None,
            [_] => format!("Moonship {}", version!()),
            many => format!("Moonship {} on {}", version!(), which(many)),
        };
        Some((crate::app::computers::update_words(&behind), about))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_that_is_offered_no_more_is_this_one_or_the_last_wherever_its_writing_ends() {
        crate::app::kept::before_or_after(|| put_away().unwrap(), "0.1.0", version!(), keep_away);
    }

    #[test]
    fn that_one_is_updated_is_not_told_again_as_another_gets_its_first_moonship() {
        let mut updates = Updates::default();
        updates.began("studio");
        updates.ended("studio", Some(true));
        let told = updates.over;
        assert!(told.is_some());
        for has in [Some(true), Some(false), None] {
            updates.ended("box", has);
            assert_eq!((updates.over, updates.round.as_slice()), (told, [("studio".to_owned(), Some(true))].as_slice()));
        }
        // One that a person stopped was none of them.
        updates.began("attic");
        updates.ended("attic", None);
        assert!(updates.round.is_empty());
    }
}
