//! The strip along the top of the card: the tabs of the project in front, a
//! branch's with its sign. A tab shows one Terminal, browser page or Helper,
//! or the Panes of a Split, a page beside a Terminal among them; open files
//! and the review of changes, those of the folder in front, come after them.
use super::*;
use crate::app::projects::Workspace;
use std::fmt::Write as _;

/// What a tab shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tab {
    Panes(Vec<u32>),
    File(u64),
}

struct Item {
    tab: Tab,
    rect: Rect,
}

#[derive(Default)]
pub(super) struct Strip {
    items: Vec<Item>,
    pub actions: Vec<(Button, Rect)>,
    /// The tabs there was no room for.
    more: Vec<Tab>,
    /// The tab of the page new work is written on, after its project's.
    new: Option<Rect>,
    /// What the conversation in front became, or can become.
    pub turned: super::turned::Turned,
    /// What is left between the tabs and the controls at its right.
    free: Rect,
}

/// What the tab of the page new work is written on says.
const NEW: &str = "New Work";

/// The least and the most a tab is made, and the room it needs beside its
/// name: the icon before it, and the cross after it, whether that shows or
/// not. A tab never moves as the one in front changes. Past the first few a
/// tab is shown only where it can say what its conversation is about: the
/// rest are one press away.
const LEAST: f64 = 84.0;
const READS: f64 = 120.0;
const FEW: usize = 3;
const MOST: f64 = 220.0;
const AROUND: f64 = 62.0;
const GAP: f64 = 4.0;
/// How wide a branch's sign is before the name of its tab.
const BRANCH: f64 = 15.;
/// How the button with the tabs there is no room for counts them: "+3".
const MORE_STYLE: Style = Style::Pill;
const FORMS: [(bool, &str); 2] = [(true, "Chat"), (false, "Terminal")];
/// The room around the segments of Chat | Terminal, inside its control,
/// and their names: smaller than a tab's, as a segmented control's are.
const FORM_PAD: f64 = 2.0;
const FORM_STYLE: Style = Style::Message;

/// Distribute the remaining space equally among labels still truncated.
/// A short shell name gives its unused width to a longer file name.
fn fit(ideal: &[i32], available: i32) -> Vec<i32> {
    let mut widths = ideal.to_vec();
    let mut left = available.max(0);
    let mut order: Vec<_> = (0..widths.len()).collect();
    order.sort_unstable_by_key(|&i| widths[i]);
    for (at, i) in order.into_iter().enumerate() {
        widths[i] = widths[i].min(left / (widths.len() - at) as i32);
        left -= widths[i];
    }
    widths
}

impl Bar {
    /// The workspaces of this window whose tabs stand in one strip with those
    /// of `id`: what is open in a project is a row beside the others in the
    /// list, on a branch or not, and a tab beside them here.
    pub(super) fn strip_of<'a>(&'a self, id: &'a str) -> Vec<&'a str> {
        self.alike(id, Workspace::stands_with)
    }

    /// Those of them in the same folder.
    pub(super) fn folder_of<'a>(&'a self, id: &'a str) -> Vec<&'a str> {
        self.alike(id, Workspace::shares_folder)
    }

    fn alike<'a>(&'a self, id: &'a str, of: fn(&Workspace, &Workspace) -> bool) -> Vec<&'a str> {
        let Some(ws) = self.projects.workspaces.iter().find(|ws| ws.id == id) else { return vec![id] };
        self.projects.workspaces.iter().filter(|other| other.id == id || of(ws, other) && self.here(&other.id)).map(|other| other.id.as_str()).collect()
    }

    /// The tabs of the project in front: each with its Panes, and right after
    /// it the Helpers opened from it, for as long as they are open.
    pub(super) fn workspace_tabs(&self) -> Vec<Vec<u32>> {
        let mut tabs = Vec::new();
        // Beside the page new work is written on stand its project's.
        let front = self.selection().filter(|_| self.new_work.is_none());
        let root = front.map(|front| if self.browsers.page(front).is_some() { front } else { self.sidebar.helpers.root(front) });
        let workspace = match &self.new_work {
            Some(page) => page.of.as_deref().filter(|of| self.here(of)),
            None => root.and_then(|root| self.workspace_id(root)),
        };
        let there = workspace.map(|id| self.strip_of(id));
        for (_, ids) in self.groups() {
            // Until the listing names its workspace, a new Terminal's tab
            // stands alone.
            let here = match &there {
                Some(there) => ids.iter().any(|&id| self.workspace_id(id).is_some_and(|ws| there.contains(&ws))),
                None => root.is_some_and(|root| ids.contains(&root)),
            };
            if !here {
                continue;
            }
            let helpers: Vec<_> = ids.iter().flat_map(|&id| self.helpers_of(id)).collect();
            tabs.push(ids);
            tabs.extend(helpers.into_iter().map(|helper| self.own_tab(helper)));
        }
        tabs
    }

    /// The Helper a tab shows, where that has nothing to tell and nothing to
    /// do: the first to go where the strip has no room for all.
    fn helper_at_rest(&self, tab: &Tab) -> Option<u32> {
        let Tab::Panes(ids) = tab else { return None };
        let id = ids.iter().copied().find(|&id| self.parent(id).is_some())?;
        let runs = self.rings(id) && self.facts.get(&id).is_some_and(|facts| facts.exited.is_none());
        (matches!(self.state(id), State::Quiet | State::Asleep) && !self.needs(id) && !runs).then_some(id)
    }

    /// The Pane of a tab that a press on it goes to: the one used last.
    pub fn tab_choice(&self, ids: &[u32]) -> u32 {
        let selected = self.selection().filter(|id| ids.contains(id));
        selected.or_else(|| self.projects.most_recent(ids)).unwrap_or(ids[0])
    }

    /// The tabs the keys step through, a Terminal for each.
    pub fn tab_order(&self) -> Vec<u32> {
        self.workspace_tabs().iter().map(|ids| self.tab_choice(ids)).collect()
    }

    /// Whether two Terminals, Helpers or pages stand in one folder.
    pub fn in_one_folder(&self, a: u32, b: u32) -> bool {
        matches!((self.workspace_id(a), self.workspace_id(b)), (Some(a), Some(b)) if a == b || self.folder_of(a).contains(&b))
    }

    /// The branch of a tab in a folder of its own, which its project's others
    /// do not stand in.
    pub(super) fn branch_of(&self, id: u32) -> Option<&str> {
        let ws = self.workspace_id(id).and_then(|id| self.projects.workspaces.iter().find(|ws| ws.id == id))?;
        (!ws.temp && ws.folder != ws.root).then(|| list::branch_of(ws).unwrap_or_default())
    }

    pub(super) fn strip(&self) -> Rect {
        let card = self.card();
        Rect { height: self.px(size::STRIP).min(card.height), ..card }
    }

    /// How wide Chat | Terminal is, as one control.
    fn forms_wide(&self) -> i32 {
        FORMS.map(|(_, name)| self.wide(FORM_STYLE, name) + self.px(20.)).iter().sum::<i32>() + 2 * self.px(FORM_PAD)
    }

    /// Chat | Terminal as one control whose right edge is `end`, a segment
    /// for each; where its left edge is.
    fn place_forms(&self, strip: &mut Strip, end: i32, y: i32) -> i32 {
        let (pad, side) = (self.px(FORM_PAD), self.px(size::TAB));
        let mut end = end - pad;
        for (form, name) in FORMS.into_iter().rev() {
            let width = self.wide(FORM_STYLE, name) + self.px(20.);
            end -= width;
            strip.actions.push((Button::Form(form), Rect { x: end, y: y + pad, width, height: side - 2 * pad }));
        }
        end - pad
    }

    /// The control both forms stand in, where both are named.
    fn forms_control(&self) -> Option<Rect> {
        let mut segments = self.tabs.actions.iter().filter(|(button, r)| matches!(button, Button::Form(_)) && r.width > r.height).map(|&(_, r)| r);
        let (a, b) = (segments.next()?, segments.next()?);
        let pad = self.px(FORM_PAD);
        let x = a.x.min(b.x);
        Some(Rect { x: x - pad, y: a.y - pad, width: (a.x + a.width).max(b.x + b.width) - x + 2 * pad, height: a.height + 2 * pad })
    }

    pub(super) fn arrange_tabs(&mut self) {
        self.tabs = self.arranged(0);
        // The sign of what is talked into elsewhere has its place between the
        // tabs and the controls: where there is none for it, these make some,
        // with the gaps that a full strip does without.
        if self.talked && self.tabs.free.width < self.px(crate::app::voice::SIGN) {
            self.tabs = self.arranged(self.px(crate::app::voice::SIGN + 3. * GAP));
        }
    }

    /// The strip with so much kept free between its tabs and its controls.
    fn arranged(&self, kept: i32) -> Strip {
        let mut strip = Strip::default();
        let bounds = self.strip();
        let px = |n: f64| self.px(n);
        let side = px(size::TAB);
        let y = px(size::LINE) - side / 2;
        let square = |x: i32| Rect { x, y, width: side, height: side };
        let mut x = bounds.x + px(8.);
        if !self.beside() {
            strip.actions.push((Button::Sidebar, self.toggle()));
            x = if self.listed() { x } else { self.toggle().x + side + px(6.) };
        }
        // What a window of its own shows goes by name before the tabs.
        let (name, tile) = self.own_name_rooms().unwrap_or_default();
        let mut end = bounds.x + bounds.width - px(8.) - self.frame_end_room();
        let tabs = self.workspace_tabs();
        // The page new work is written on stands after its project's tabs,
        // and before what opens another. What else the strip has is for a
        // conversation: beside the page is the panel's button alone.
        let page = self.new_work.is_some();
        let panes = !tabs.is_empty() && !page;
        // Beside the files of a workspace alone in its window too.
        let files = !self.documents.is_empty() && self.held_workspace().is_some();
        let adds = if page { self.workspace_in_front().is_some() } else { panes || files };
        if page {
            if adds {
                end -= side;
                strip.actions.push((Button::Panel, square(end)));
                end -= px(GAP);
            }
        } else if self.panel_fits() || panes {
            // What the panel's button tells never takes the room of a tab,
            // beside the buttons that open and split one. The branch before it
            // leaves two or three of them so much that they can be read.
            let needs = (tabs.len() + self.documents.len()).min(2) as i32 * px(LEAST + GAP) + (1 + i32::from(panes)) * (side + px(GAP));
            let forms = if panes && self.form.is_some() { self.forms_wide() + px(GAP) } else { 0 };
            let folded = if panes { self.folded_room() } else { 0 };
            let beside = tile + forms + folded + side + px(super::actions::NAMED) + 2 * px(GAP);
            let told = Some(self.pill_width()).filter(|width| end - width - px(GAP) - x - tile >= needs).unwrap_or(side);
            let (width, kept) = self.pill_on(end - x - beside).unwrap_or((told, told));
            strip.actions.push((Button::Panel, Rect { width, ..square(end - width) }));
            end -= kept + px(GAP);
        }
        let mut tabs: Vec<_> = tabs.into_iter().map(Tab::Panes).collect();
        tabs.extend(self.documents.iter().map(|document| Tab::File(document.key)));
        // The two forms of the conversation in front, the one shown lit, by
        // their names: the last to go. They stay while one tab, the button
        // with the others and "+" keep their room beside them and the
        // actions folded into one "…"; the actions fold first.
        let more = self.more_wide(tabs.len());
        let one_tab = px(LEAST + GAP) + more + px(GAP) + side + kept;
        let folded = if panes { self.folded_room() } else { 0 };
        if panes {
            let forms = if self.form.is_some() { self.forms_wide() + px(GAP) } else { 0 };
            end = self.place_turned(&mut strip, end, y, end - x - tile - folded - forms - one_tab);
        }
        let forms = !page && self.form.is_some() && end - x - tile - folded - self.forms_wide() - px(GAP) >= one_tab;
        let keep = if forms { self.forms_wide() + px(GAP) } else { 0 };
        // The words of the name go before those two, where one tab or two
        // could not be read beside them, and the tile stays. The actions,
        // which fold before that, stay folded then.
        let own = if page { self.wide(Style::Tab, NEW) + px(32. + 12. + GAP) } else { 0 };
        let read = own + (tabs.len() as i32).clamp(i32::from(!page), 2) * px(READS + GAP) + side + kept;
        let named = if end - x - name - folded - keep >= read { name } else { tile };
        if panes {
            end = self.place_actions(&mut strip, x + name + keep + kept, end, y);
        }
        if named > 0 {
            strip.actions.push((Button::OwnName, Rect { width: named - px(super::own_name::GAP), ..square(x) }));
            x += named;
        }
        if forms {
            end = self.place_forms(&mut strip, end, y) - px(GAP);
        }
        // A page in front alone has its menu in the strip: a "…" of its
        // own, or the one the actions fold into.
        if let Some(key) = self.page_alone()
            && !strip.actions.iter().any(|(button, _)| *button == Button::Folded)
        {
            end -= side;
            strip.actions.push((Button::PageMenu(key), square(end)));
            end -= px(GAP);
        }
        // Before it what fills the window with the page, and leads back, and
        // the profile the page is in: each where a tab still has its room,
        // the profile first.
        if let Some(key) = self.page_alone() {
            let least = one_tab.min(px(LEAST + GAP) + more) + side + px(GAP) + kept;
            let profile = self.profile_room(key, x, end, least);
            let taken = profile.map_or(0, |width| width + px(GAP));
            if end - taken - x - side - px(GAP) >= least {
                end -= side;
                strip.actions.push((self.fill_button(key), square(end)));
                end -= px(GAP);
            }
            if let Some(width) = profile {
                end -= width;
                strip.actions.push((Button::PageProfile(key), Rect { width, ..square(end) }));
                end -= px(GAP);
            }
        }
        // What opens another stays in reach, however many there are, and so
        // does the page's own tab.
        let mut room = end - x - side - px(GAP) - kept;
        // The page's own tab leaves the button with the others its place.
        let others = if tabs.is_empty() { 0 } else { more + px(GAP) };
        let new = page.then(|| (self.wide(Style::Tab, NEW) + px(32. + 12.)).min(room + px(GAP) - others).max(side));
        room -= new.map_or(0, |new| new + px(GAP));
        let who = |tab: &Tab| match tab {
            Tab::Panes(ids) if ids.len() == 1 && self.browsers.page(ids[0]).is_some() => {
                let who = self.page_agents(ids[0]);
                self.page_marks_wide(ids[0]) + if who.is_empty() { 0 } else { self.wide(Style::Tab, &who) + px(5.) }
            }
            // The colour of its profile, as a mark before its title.
            Tab::Panes(ids) if self.browsers.page(ids[0]).is_none() && self.tab_hue(ids).is_some() => px(crate::app::new_tab::MARK),
            _ => 0,
        };
        let sign = |tab: &Tab| matches!(tab, Tab::Panes(ids) if self.branch_of(ids[0]).is_some()).then(|| px(BRANCH)).unwrap_or_default();
        let ideal: Vec<_> = tabs.iter().map(|tab| (self.wide(Style::Tab, &self.tab_title(tab)) + sign(tab) + who(tab) + px(AROUND)).clamp(px(LEAST), px(MOST)) + px(GAP)).collect();
        let fits = |space: i32| {
            // Beside the page's own tab a tab reads, or it is one press away.
            if page && space < px(LEAST) {
                return 0;
            }
            let at = |least: f64| (space / px(least + GAP)).max(1) as usize;
            at(READS).max(at(LEAST).min(FEW))
        };
        let all = |shown: &[usize], space: i32| shown.iter().map(|&at| ideal[at]).sum::<i32>() <= space || shown.len() <= fits(space);
        let mut shown: Vec<usize> = (0..tabs.len()).collect();
        let space = if all(&shown, room) { room } else { room - more - px(GAP) };
        if space < room {
            // The Helpers at rest give way before anything else does, the
            // oldest first.
            let mut rest: Vec<_> = shown.iter().filter(|&&at| !self.tab_in_front(&tabs[at])).filter_map(|&at| Some((self.helper_at_rest(&tabs[at])?, at))).collect();
            rest.sort_unstable();
            for (_, helper) in rest {
                if all(&shown, space) {
                    break;
                }
                shown.retain(|&at| at != helper);
            }
        }
        let count = if all(&shown, space) { shown.len() } else { fits(space) };
        let front = shown.iter().rposition(|&at| self.tab_in_front(&tabs[at])).unwrap_or(0);
        let skip = (front + 1).saturating_sub(count);
        let shown = &shown[skip.min(shown.len())..(skip + count).min(shown.len())];
        let widths = fit(&shown.iter().map(|&at| ideal[at]).collect::<Vec<_>>(), space);
        for (at, tab) in tabs.into_iter().enumerate() {
            let Some(width) = shown.iter().position(|&one| one == at).map(|one| widths[one]) else {
                strip.more.push(tab);
                continue;
            };
            let rect = Rect { x, y, width: (width - px(GAP)).max(1), height: side };
            strip.items.push(Item { tab, rect });
            x += width;
        }
        if !strip.more.is_empty() {
            let width = self.more_wide(strip.more.len());
            strip.actions.push((Button::More, Rect { width, ..square(x) }));
            x += width + px(GAP);
        }
        if let Some(width) = new {
            strip.new = Some(Rect { x, y, width, height: side });
            x += width + px(GAP);
        }
        // Nothing opens beside nothing: an empty window has its own buttons.
        if adds {
            strip.actions.push((Button::Add, square(x)));
            x += side + px(GAP);
        }
        strip.free = Rect { x, y, width: (end - x).max(0), height: side };
        strip
    }

    /// Keeps room in the strip for the sign of what is talked into out of
    /// sight, or gives it back. Whether that is new.
    pub fn talks_elsewhere(&mut self, talked: bool) -> bool {
        let changed = std::mem::replace(&mut self.talked, talked) != talked;
        if changed {
            self.arrange_tabs();
        }
        changed
    }

    /// Whether it keeps it now.
    pub fn talked_elsewhere(&self) -> bool {
        self.talked
    }

    /// The room between the tabs and the controls, where that is in sight:
    /// the list or the panel of a narrow window may lie over it.
    pub fn strip_free(&self) -> Option<Rect> {
        let r = self.tabs.free;
        let ends = [r.x, r.x + r.width].map(f64::from);
        (r.width > 0 && !ends.iter().any(|&x| self.owns(x) || self.panel_covers(x))).then_some(r)
    }

    /// How wide the button with the tabs there is no room for is, counting
    /// so many: "+3" and its chevron.
    fn more_wide(&self, count: usize) -> i32 {
        self.px(7.) + self.wide(MORE_STYLE, &format!("+{count}")) + self.px(3. + 10. + 7.)
    }

    /// That button: how many tabs it holds, and its chevron.
    fn more_marks(&self, r: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let over = crate::app::look::lit(r, self.pointer.is_some_and(|(x, y)| r.contains(x, y))) || self.lit.get() == Some(Button::More);
        let mut p = Paint { marks, scale: self.scale };
        if over {
            p.fill(r, 7., c.tab);
        }
        let ink = if over { c.label } else { c.secondary };
        let words = format!("+{}", self.tabs.more.len());
        let x = r.x + p.px(7.);
        let wide = self.wide(MORE_STYLE, &words);
        p.text(Rect { x, width: wide + 1, ..r }, &words, MORE_STYLE, Align::Start, ink);
        p.sized(Rect { x: x + wide + p.px(3.), width: p.px(10.), ..r }, Icon::Down, 10., ink);
    }

    /// The tabs a menu offers: those there is no room for, with their names.
    pub fn more_tabs(&self) -> Vec<(Tab, String)> {
        self.tabs.more.iter().map(|tab| (tab.clone(), self.tab_title(tab).into_owned())).collect()
    }

    /// The icon a tab shows before its name, as that menu shows it too: a
    /// file's, a page's, or how the Terminal that speaks for the others
    /// stands.
    pub fn tab_icon(&self, tab: &Tab, theme: &Theme) -> Icon {
        match tab {
            Tab::File(key) => match self.document(*key) {
                Some(document) if document.review => Icon::Branch,
                Some(document) if document.pull => Icon::PullRequest,
                _ => Icon::File,
            },
            Tab::Panes(ids) if ids.iter().all(|&id| self.browsers.page(id).is_some()) => Icon::Browser,
            Tab::Panes(ids) => self.speaks(ids).map_or(Icon::Prompt, |id| self.icon(id, theme).0),
        }
    }

    /// Of a tab's Terminals the one that asks most of the user, which speaks
    /// for the others: of two at rest an agent before a shell, and one that
    /// is awake before one asleep.
    fn speaks(&self, ids: &[u32]) -> Option<u32> {
        let terminals = ids.iter().copied().filter(|&id| self.browsers.page(id).is_none());
        terminals.max_by_key(|&id| {
            let state = self.state(id);
            (state.max(State::Quiet), self.agent(id).is_some(), state, std::cmp::Reverse(id))
        })
    }

    /// How many tabs a workspace holds, as the strip counts them.
    pub fn tabs_in(&self, workspace: &str) -> usize {
        self.groups().iter().filter(|(_, ids)| ids.iter().any(|&id| self.workspace_id(id) == Some(workspace))).count()
    }

    fn tab_title<'a>(&'a self, tab: &Tab) -> Cow<'a, str> {
        match tab {
            // A page beside a Terminal goes by the Terminal's name.
            Tab::Panes(ids) if ids.len() > 1 => {
                let terminals: Vec<_> = ids.iter().filter(|&&id| self.browsers.page(id).is_none()).collect();
                let names = if terminals.is_empty() { ids.iter().collect() } else { terminals };
                Cow::Owned(names.into_iter().map(|&id| self.pane_title(id)).collect::<Vec<_>>().join(" · "))
            }
            Tab::Panes(ids) => ids.first().map_or(Cow::Borrowed(""), |&id| self.pane_title(id)),
            Tab::File(key) => Cow::Borrowed(self.document(*key).map_or("", |document| document.label(&self.documents))),
        }
    }

    pub(super) fn tab_texts(&self) -> Vec<(Style, String)> {
        let tabs = self.workspace_tabs();
        // What the button with the tabs there is no room for can count.
        let counts = (1..=tabs.len() + self.documents.len()).map(|count| (MORE_STYLE, format!("+{count}")));
        let files = self.documents.iter().map(|document| Tab::File(document.key));
        let titles = tabs.into_iter().map(Tab::Panes).chain(files).map(|tab| (Style::Tab, self.tab_title(&tab).into_owned()));
        // A page's agents after its title, and the titles over pages.
        let agents = self.browsers.keys().map(|key| (Style::Tab, self.page_agents(key)));
        let lines = self.browsers.slots.iter().filter(|slot| slot.line > 0).map(|slot| (Style::Helper, self.name(slot.key).into_owned()));
        let forms = FORMS.map(|(_, name)| (FORM_STYLE, name.to_owned()));
        titles.chain(agents).chain(lines).chain(Bar::panel_texts()).chain(forms).chain([(Style::Tab, NEW.to_owned())]).chain(self.action_texts()).chain(self.profile_texts()).chain(self.own_name_texts()).chain(counts).collect()
    }

    /// Whether a tab is of what the card shows.
    fn tab_in_front(&self, tab: &Tab) -> bool {
        match tab {
            Tab::Panes(ids) => self.new_work.is_none() && !self.file_replaces_terminal() && self.selection().is_some_and(|id| ids.contains(&id)),
            Tab::File(key) => self.document(*key).is_some_and(|document| document.active),
        }
    }

    /// The tab of the page new work is written on: a press on it gives its
    /// words the keys.
    pub(super) fn new_work_tab(&self) -> Option<Rect> {
        self.tabs.new
    }

    /// Whether that page is what the card shows, with nothing of its
    /// project before it.
    fn new_work_in_front(&self) -> bool {
        self.new_work.as_ref().is_some_and(|page| !page.behind)
    }

    fn item_at(&self, x: f64, y: f64) -> Option<&Item> {
        if self.owns(x) || self.panel_covers(x) {
            return None;
        }
        self.tabs.items.iter().find(|item| item.rect.contains(x, y))
    }

    /// The Terminal a press on a tab goes to.
    pub fn tab_at(&self, x: f64, y: f64) -> Option<u32> {
        match &self.item_at(x, y)?.tab {
            Tab::Panes(ids) => Some(self.tab_choice(ids)),
            Tab::File(_) => None,
        }
    }

    pub(super) fn file_at(&self, x: f64, y: f64) -> Option<(u64, bool)> {
        let item = self.item_at(x, y)?;
        let Tab::File(key) = item.tab else { return None };
        Some((key, self.cross(item.rect).contains(x, y)))
    }

    pub(super) fn file_tabs(&self) -> impl Iterator<Item = (u64, Rect, Rect)> {
        self.tabs.items.iter().filter_map(|item| match item.tab {
            Tab::File(key) => Some((key, item.rect, self.cross(item.rect))),
            Tab::Panes(_) => None,
        })
    }

    /// Where a tab is closed, at its end.
    fn cross(&self, tab: Rect) -> Rect {
        let side = self.px(20.);
        Rect { x: tab.x + tab.width - side - self.px(4.), y: tab.y + (tab.height - side) / 2, width: side, height: side }
    }

    /// What a tab's cross closes: its one Terminal, a page beside it staying,
    /// or its page. A Split is closed Pane by Pane, at the lines over them.
    fn closer(&self, ids: &[u32]) -> Option<u32> {
        let terminals: Vec<_> = ids.iter().copied().filter(|&id| self.browsers.page(id).is_none()).collect();
        match (&terminals[..], ids) {
            ([terminal], _) => Some(*terminal),
            ([], [page]) => Some(*page),
            _ => None,
        }
    }

    pub(super) fn tab_close_at(&self, x: f64, y: f64) -> Option<Button> {
        let item = self.item_at(x, y)?;
        match &item.tab {
            Tab::Panes(ids) if self.cross(item.rect).contains(x, y) => self.closer(ids).map(Button::Close),
            _ => None,
        }
    }

    pub(super) fn tab_width(&self, id: u32) -> Option<i32> {
        self.tab_rect(id).map(|tab| tab.width)
    }

    pub(super) fn tab_rect(&self, id: u32) -> Option<Rect> {
        self.tabs.items.iter().find(|item| matches!(&item.tab, Tab::Panes(ids) if ids.contains(&id))).map(|item| item.rect)
    }

    pub(super) fn tab_tip(&self, x: f64, y: f64) -> Option<Cow<'_, str>> {
        let item = self.item_at(x, y)?;
        match &item.tab {
            Tab::Panes(ids) => {
                let folder = self.works_in(ids[0]).map(|folder| self.abbreviate(folder)).unwrap_or_default();
                let title = self.tab_title(&item.tab);
                // The profile it runs in, where the title does not say it.
                let profile = self.profile_title(ids[0]).or_else(|| self.page_profile_name(ids[0])).filter(|profile| !title.contains(profile)).unwrap_or_default();
                // And whose account that is: one without a name is told by
                // nothing else (0.55).
                let who = self.profile_of(ids[0]).map(|profile| super::super::text_field::visible(self.foot.who(profile))).unwrap_or_default();
                let asleep = self.speaks(ids).and_then(|id| self.asleep_since(id)).or_else(|| self.page_there_tip(ids[0])).unwrap_or_default();
                // Which branch it stands on, where that is not its project's.
                let branch = self.branch_of(ids[0]).filter(|branch| !branch.is_empty()).map(|branch| format!("On {branch}")).unwrap_or_default();
                if [profile, &who, &branch, &folder, &asleep].iter().all(|said| said.is_empty()) {
                    return Some(title);
                }
                Some(Cow::Owned([title.as_ref(), profile, &who, &branch, &folder, &asleep].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ")))
            }
            Tab::File(_) => self.document_tip(x, y).map(Cow::Borrowed),
        }
    }

    /// The strip is a part of the Core's one order. Where something let go
    /// of at a point of the strip goes in it, and the line that shows so.
    pub(super) fn tab_slot(&self, drag: &Drag, (x, y): (f64, f64)) -> Option<(u32, Rect)> {
        if !self.strip().contains(x, y) {
            return None;
        }
        // A Helper stays with the one that opened it.
        let tabs: Vec<_> = self.tabs.items.iter().filter_map(|item| match &item.tab {
            Tab::Panes(ids) if self.parent(ids[0]).is_none() => Some((ids[0], item.rect)),
            _ => None,
        }).collect();
        let groups = self.groups();
        let place = |id: u32| groups.iter().position(|(_, ids)| ids.contains(&id));
        let from = place(drag.id)?;
        let over = tabs.iter().rfind(|(_, r)| x >= f64::from(r.x)).or(tabs.first())?;
        let mut after = x >= f64::from(over.1.x + over.1.width / 2);
        // Pinned ones stay before the others: over one of those it goes as
        // near as it may.
        let pinned = groups[from].0;
        let alike = |(id, _): &&(u32, Rect)| place(*id).is_some_and(|at| groups[at].0 == pinned);
        let (target, r) = if alike(&over) {
            *over
        } else {
            after = pinned;
            *if pinned { tabs.iter().rfind(alike) } else { tabs.iter().find(alike) }?
        };
        let to = place(target)?;
        let mut slot = to + usize::from(after);
        if drag.whole || groups[from].1.len() == 1 {
            slot -= usize::from(from < slot);
            if slot == from {
                return None;
            }
        }
        let width = self.px(2.).max(1);
        let gap = self.px(GAP) / 2;
        let line = Rect { x: if after { r.x + r.width + gap } else { r.x - gap } - width / 2, width, ..r };
        Some((slot as u32 + 1, line))
    }

    /// Whether an arc turns in the strip or over a Pane.
    pub(super) fn tabs_turn(&self) -> bool {
        let turns = |id: u32| matches!(self.state(id), State::Working | State::Waking);
        self.tabs.items.iter().any(|item| matches!(&item.tab, Tab::Panes(ids) if ids.iter().any(|&id| turns(id))))
    }

    /// The icon and name of a tab, in its colors: a page's with the agents
    /// that work with it, in grey after its title. A branch's has its sign
    /// before the name, where the tab has room for more than that.
    pub(super) fn tab_face(&self, ids: &[u32], r: Rect, ink: Rgb, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let mut x = r.x + self.px(32.);
        let title = self.tab_title(&Tab::Panes(ids.to_vec())).into_owned();
        let end = r.x + r.width - self.px(10.);
        if ids.first().is_some_and(|&id| self.branch_of(id).is_some()) && end - x > self.px(40.) {
            let mut p = Paint { marks, scale: self.scale };
            p.sized(Rect { x, width: p.px(11.), ..r }, Icon::Branch, 11., theme.chrome.secondary);
            x += p.px(BRANCH);
        }
        if let [key] = ids[..]
            && self.browsers.page(key).is_some()
        {
            self.page_icon(key, Rect { x: r.x + self.px(10.), width: self.px(14.), ..r }, 14., true, theme, marks);
            let end = match self.tab_rect(key).filter(|tab| (tab.x, tab.y) == (r.x, r.y)) {
                Some(tab) => self.page_tab_end(key, tab, end, theme, marks),
                None => end,
            };
            let who = self.page_agents(key);
            let wide = if who.is_empty() { end - x } else { self.wide(Style::Tab, &title).min(end - x) + 1 };
            self.draw_page_title(key, Rect { x, width: wide, ..r }, Style::Tab, ink, marks);
            let at = x + wide + self.px(5.);
            if !who.is_empty() && at < end {
                let mut p = Paint { marks, scale: self.scale };
                p.text(Rect { x: at, width: end - at, ..r }, &who, Style::Tab, Align::Start, theme.chrome.tertiary);
            }
            return;
        }
        let Some(id) = self.speaks(ids) else { return };
        let (icon, color) = self.icon(id, theme);
        let mut p = Paint { marks, scale: self.scale };
        p.sized(Rect { x: r.x + p.px(10.), width: p.px(14.), ..r }, icon, 14., color);
        // The colour of the profile it runs in, before its title, where
        // the tab has room for more than the mark.
        let x = match self.tab_hue(ids) {
            Some(hue) if end - x > p.px(40.) => crate::app::new_tab::mark(&mut p, x, r, hue, theme),
            _ => x,
        };
        p.text(Rect { x, width: end - x, ..r }, &title, Style::Tab, Align::Start, ink);
    }

    /// The colour of the profile a tab's first agent runs in.
    fn tab_hue(&self, ids: &[u32]) -> Option<usize> {
        ids.iter().filter(|&&id| self.browsers.page(id).is_none()).find_map(|&id| self.profile_hue(id))
    }

    pub(super) fn tab_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let bounds = self.strip();
        let line = self.px(0.5).max(1);
        if !self.tabs.items.is_empty() || self.tabs.new.is_some() {
            marks.push(filled(Rect { y: bounds.y + bounds.height - line, height: line, ..bounds }, 0., self.scale, c.rule));
        }
        if let Some(r) = self.tabs.new {
            let front = self.new_work_in_front();
            let over = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            let mut p = Paint { marks, scale: self.scale };
            if front || over {
                p.fill(r, 8., if front { c.tab } else { c.hover });
            }
            let ink = if front || over { c.label } else { c.secondary };
            p.sized(Rect { x: r.x + p.px(10.), width: p.px(14.), ..r }, Icon::Pencil, 14., ink);
            let x = r.x + p.px(32.);
            p.text(Rect { x, width: r.x + r.width - p.px(10.) - x, ..r }, NEW, Style::Tab, Align::Start, ink);
        }
        let pointed = self.pointer.and_then(|(x, y)| self.item_at(x, y)).map(|item| item.rect);
        for item in &self.tabs.items {
            let r = item.rect;
            let front = self.tab_in_front(&item.tab);
            let over = pointed == Some(r);
            if front || over {
                marks.push(filled(r, 8., self.scale, if front { c.tab } else { c.hover }));
            }
            let ink = if front || over { c.label } else { c.secondary };
            let cross = self.cross(r);
            let closes = match &item.tab {
                Tab::Panes(ids) => self.closer(ids).is_some(),
                Tab::File(_) => true,
            };
            // A tab narrower than the least has room for one of them: its
            // name, until the pointer is on it.
            let shows = closes && (over || front && r.width >= self.px(LEAST));
            // The name ends where the cross starts, if that shows.
            let face = if shows { Rect { width: cross.x - r.x + self.px(8.), ..r } } else { r };
            match &item.tab {
                Tab::Panes(ids) => self.tab_face(ids, face, ink, theme, marks),
                Tab::File(key) => self.document_face(*key, face, ink, theme, marks),
            }
            if shows {
                let hot = self.pointer.is_some_and(|(x, y)| cross.contains(x, y));
                let mut p = Paint { marks, scale: self.scale };
                if hot {
                    p.fill(cross, 6., c.tab);
                }
                p.sized(cross, Icon::Close, 13., if hot { c.label } else { c.secondary });
            }
        }
        if let Some(control) = self.forms_control() {
            crate::app::look::segment_ground(&mut Paint { marks, scale: self.scale }, control, theme);
        }
        for &(button, r) in &self.tabs.actions {
            if button == Button::Sidebar && self.listed() {
                continue;
            }
            let chosen = match button {
                Button::Panel => self.panel().is_some(),
                _ => false,
            };
            if button == Button::Panel && r.width > r.height {
                self.pill_marks(r, theme, marks);
                continue;
            }
            if button == Button::More {
                self.more_marks(r, theme, marks);
                continue;
            }
            if matches!(button, Button::Run | Button::Actions | Button::OpenIn | Button::Editors | Button::Folded) {
                self.action_marks(button, r, theme, marks);
                continue;
            }
            if button == Button::OwnName {
                self.own_name_marks(r, theme, marks);
                continue;
            }
            if let Button::PageProfile(key) = button {
                self.profile_marks(key, r, theme, marks);
                continue;
            }
            if matches!(button, Button::Turn | Button::TurnBack) {
                self.turned_marks(button, r, theme, marks);
                continue;
            }
            if let Button::Form(form) = button
                && r.width > r.height
            {
                let chosen = self.form == Some(form);
                let over = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
                let mut p = Paint { marks, scale: self.scale };
                if chosen {
                    crate::app::look::segment_chosen(&mut p, r, theme);
                } else if over {
                    p.fill(r, 6., c.hover);
                }
                let name = FORMS.iter().find(|(f, _)| *f == form).map_or("", |(_, name)| name);
                p.text(r, name, FORM_STYLE, Align::Center, if chosen || over { c.label } else { c.secondary });
                continue;
            }
            self.button_mark(button, r, 16., theme, marks);
            if chosen {
                let mut p = Paint { marks, scale: self.scale };
                p.sized(r, button.icon(), 16., c.label);
            }
        }
    }

    pub(super) fn describe_tabs(&self, out: &mut String) {
        self.describe_turned(out);
        if let Some(r) = self.tabs.new {
            let front = if self.new_work_in_front() { "front" } else { "back" };
            let _ = writeln!(out, "tab-new page {r} {front} {NEW}");
        }
        for item in &self.tabs.items {
            let Tab::Panes(ids) = &item.tab else { continue };
            let title = self.tab_title(&item.tab);
            let front = if self.tab_in_front(&item.tab) { "front" } else { "back" };
            for id in ids {
                let _ = writeln!(out, "tab {id} {} {front} {title}", item.rect);
            }
            if let Some(id) = self.closer(ids) {
                let _ = writeln!(out, "button {id}.close {}", self.cross(item.rect));
            }
        }
        self.describe_documents(out);
        self.describe_own_name(out);
        if let Some(control) = self.forms_control() {
            let _ = writeln!(out, "forms strip {control}");
        }
        for (button, rect) in &self.tabs.actions {
            if *button != Button::Sidebar || !self.listed() {
                let words = match button {
                    Button::Panel if rect.width > self.px(size::TAB) => self.pill_words(*rect),
                    Button::Form(form) if self.form == Some(*form) => " shown".into(),
                    Button::Run | Button::OpenIn | Button::Folded => self.action_words(*button),
                    Button::More => format!(" +{}", self.tabs.more.len()),
                    Button::PageProfile(key) => self.profile_words(*key),
                    _ if self.lit.get() == Some(*button) => " open".into(),
                    _ => String::new(),
                };
                let _ = writeln!(out, "button {} {rect}{words}", button.name());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Orbit with Terminals 1 and 2, the first in front, and Atlas with 9.
    fn orbit() -> Bar {
        let mut bar = Bar::new(Default::default());
        for (name, terminals) in [("orbit", vec![1, 2]), ("atlas", vec![9])] {
            bar.sidebar.rows.extend(terminals.iter().map(|&id| Node::Terminal(id)));
            bar.projects.workspaces.push(Workspace {
                id: name.into(),
                added: bar.projects.workspaces.len(),
                root: format!("/code/{name}"),
                project: name.into(),
                shared_prefix: 0,
                folder: format!("/code/{name}"),
                name: name.into(),
                branch: String::new(),
                git: false,
                own: true,
                deletable: false,
                terminals,
                setup: None,
                temp: false,
                keep_in: None,
                checkout: None,
                named: false,
                repositories: vec![],
            });
        }
        bar.projects.index();
        bar.projects.ready = true;
        bar.look_at(1);
        bar
    }

    #[test]
    fn a_tab_of_an_agent_asleep_has_the_moon_and_its_tip_says_since_when() {
        use crate::asleep::{ASLEEP, WAKING};
        let mut bar = orbit();
        let agent = |id: u32, status: &str, sleep: u32| Facts { id, status: status.into(), app: "claude".into(), program: "claude".into(), title: "Fix the login".into(), folder: "/code/orbit".into(), sleep, ..Facts::default() };
        let theme = Theme::named("dark").unwrap();
        bar.facts.insert(1, agent(1, "idle", ASLEEP));
        bar.facts.insert(2, Facts { id: 2, program: "zsh".into(), ..Facts::default() });
        let now = crate::core::seconds();
        bar.sidebar.asleep = vec![(1, now)];
        bar.lay_out((1600, 1000), 1.);
        let tab = bar.tab_rect(1).unwrap();
        let tip = |bar: &Bar| bar.tab_tip(f64::from(tab.x + 4), f64::from(tab.y + 4)).unwrap().into_owned();
        let since = tidy::until_words(now, now);
        assert_eq!(tip(&bar), format!("Fix the login · /code/orbit · Asleep since {since}"));
        // Beside a shell the sleeper speaks, beside an agent that is awake
        // that one does, and one on its way back turns.
        let icon = |bar: &Bar, ids: &[u32]| bar.tab_icon(&Tab::Panes(ids.to_vec()), &theme);
        assert_eq!((icon(&bar, &[1]), icon(&bar, &[2, 1]), icon(&bar, &[2])), (Icon::Moon, Icon::Moon, Icon::Prompt));
        assert_eq!(bar.icon(1, &theme), (Icon::Moon, theme.chrome.secondary));
        assert!(!bar.tabs_turn());
        bar.facts.insert(2, agent(2, "idle", 0));
        assert_eq!(icon(&bar, &[1, 2]), Icon::Claude);
        bar.facts.insert(1, agent(1, "idle", WAKING));
        assert!(matches!(icon(&bar, &[1, 2]), Icon::Spinner(_)) && bar.tabs_turn());
        // Awake again it says nothing of it, whatever was told before.
        bar.facts.insert(1, agent(1, "idle", 0));
        assert_eq!(tip(&bar), "Fix the login · /code/orbit");
    }

    /// Work begun in the project's own folder, and work on a branch in a folder
    /// of its own, are rows beside each other in the list and tabs beside each
    /// other here; what is in no project stands alone.
    #[test]
    fn what_is_open_in_a_project_stands_in_one_strip_a_branch_with_its_sign() {
        let mut bar = orbit();
        for (id, folder, temp, terminals) in [("colours", "/code/orbit", false, vec![3, 4]), ("branch", "/code/orbit-fix", false, vec![5]), ("temp", "/code/orbit", true, vec![6])] {
            bar.sidebar.rows.extend(terminals.iter().map(|&id| Node::Terminal(id)));
            let of = bar.projects.workspaces[0].clone();
            bar.projects.workspaces.push(Workspace { id: id.into(), added: bar.projects.workspaces.len(), folder: folder.into(), name: id.into(), branch: "ada/fix".into(), own: false, temp, terminals, ..of });
        }
        bar.projects.index();
        let strip = |bar: &mut Bar, id: u32| {
            bar.look_at(id);
            bar.workspace_tabs()
        };
        let one = [vec![1], vec![2], vec![3], vec![4], vec![5]];
        for id in 1..=5 {
            assert_eq!(strip(&mut bar, id), one, "{id}");
        }
        assert_eq!((strip(&mut bar, 6), strip(&mut bar, 9)), (vec![vec![6]], vec![vec![9]]));
        // Whose files are others is no place for a Pane, nor for a page.
        assert!(bar.in_one_folder(1, 4) && bar.in_one_folder(4, 2) && !bar.in_one_folder(1, 5) && !bar.in_one_folder(6, 1) && !bar.in_one_folder(1, 9));
        bar.look_at(1);
        assert_eq!([1, 5].map(|id| bar.tab_moves(id).right), [Ok(()), Err(moves::APART)]);
        // The branch's says so before its name, and which it is in its tip.
        assert_eq!([1, 3, 5, 6].map(|id| bar.branch_of(id)), [None, None, Some("ada/fix"), None]);
        bar.lay_out((1800, 900), 1.0);
        let theme = Theme::named("dark").unwrap();
        let signs = |bar: &Bar, id: u32| {
            let mut marks = Vec::new();
            bar.tab_face(&[id], bar.tab_rect(id).unwrap(), theme.chrome.label, &theme, &mut marks);
            marks.iter().filter(|mark| matches!(mark, Mark::Icon { icon: Icon::Branch, .. })).count()
        };
        assert_eq!([1, 3, 5].map(|id| signs(&bar, id)), [0, 0, 1]);
        let tab = bar.tab_rect(5).unwrap();
        assert!(bar.tab_tip(f64::from(tab.x + 4), f64::from(tab.y + 4)).unwrap().contains(" · On ada/fix"));
        // As the window has them, not by which work was begun first.
        bar.sidebar.rows.rotate_right(4);
        assert_eq!(strip(&mut bar, 1), [vec![3], vec![4], vec![5], vec![1], vec![2]]);
    }

    #[test]
    fn a_new_terminal_in_front_keeps_the_tabs_of_the_workspace_the_window_asked_for_it_in() {
        let mut bar = orbit();
        assert_eq!(bar.workspace_tabs(), [vec![1], vec![2]]);
        // The window asks for one in Orbit; the Sidebar shows a new one in
        // front before its number came.
        let waiting = bar.projects.asking("orbit".into(), bar.ids());
        bar.sidebar.rows.push(Node::Terminal(3));
        bar.look_at(3);
        assert_eq!(bar.workspace_tabs(), [vec![1], vec![2], vec![3]]);
        assert_eq!(bar.workspace_id(3), Some("orbit"));
        // Behind, it is no tab of Orbit's until its number came.
        bar.look_at(1);
        assert_eq!(bar.workspace_tabs(), [vec![1], vec![2]]);
        // Its number is another's: this one stands alone, as one opened
        // elsewhere does until a listing tells of it.
        drop(waiting);
        bar.look_at(3);
        assert_eq!(bar.workspace_tabs(), [vec![3]]);
        bar.opened(3, "orbit");
        assert_eq!(bar.workspace_tabs(), [vec![1], vec![2], vec![3]]);
        // One that was there when the window asked is not taken for it.
        bar.sidebar.rows.push(Node::Terminal(4));
        let waiting = bar.projects.asking("orbit".into(), bar.ids());
        bar.look_at(4);
        assert_eq!(bar.workspace_tabs(), [vec![4]]);
        drop(waiting);
    }

    /// The rectangle of the first line of the scene that begins so.
    fn place(bar: &Bar, start: &str) -> Option<Rect> {
        let scene = bar.describe();
        let line = scene.lines().find_map(|line| line.strip_prefix(start))?;
        let n: Vec<i32> = line.split(' ').map_while(|n| n.parse().ok()).take(4).collect();
        Some(Rect { x: n[0], y: n[1], width: n[2], height: n[3] })
    }

    #[test]
    fn as_the_strip_narrows_its_actions_fold_into_one_button_first_and_chat_and_terminal_go_last() {
        let mut bar = orbit();
        let body = r#"{"list":[{"id":"dev","name":"Dev Server","command":"npm run dev","icon":"play","key":1,"source":"own","on":true}],"last":"dev"}"#;
        let actions = crate::app::actions::Actions::read(body, &crate::json::parse(body).unwrap()).unwrap();
        bar.projects.actions = Some(std::collections::HashMap::from([("/code/orbit".to_owned(), actions)]));
        bar.set_editor(Some("VS Code"));
        bar.show_form(Some(true));
        let mut glyphs = Glyphs::new(desktop::font::Font::monospaced(13.0).expect("monospaced font"), 1.0);
        let mut seen = Vec::new();
        for width in (560..1800).rev().step_by(10) {
            bar.lay_out((width, 800), 1.0);
            bar.measure(&mut glyphs);
            let scene = bar.describe();
            let has = |start: &str| scene.lines().any(|line| line.starts_with(start));
            let named = has("button actions.run ") && has("button actions.open-in ");
            let (folded, forms) = (has("button actions.folded "), has("forms strip "));
            // By their names or folded into one "…": never their icons
            // alone, nor the first letters of the action's name.
            assert!(named != folded, "{width}: {scene}");
            for start in ["button actions.run ", "button actions.open-in "] {
                assert!(place(&bar, start).is_none_or(|r| r.width > r.height + 40), "{start}in {width}: {scene}");
            }
            // The actions fold first: while they say their names, Chat |
            // Terminal does too. It goes last, and is never an icon.
            assert!(!named || forms, "{width}: {scene}");
            assert!(forms || !has("button show-chat ") && !has("button show-terminal "), "{width}: {scene}");
            // As wide as the strip is, to the panel's button at its end:
            // the panel beside the work goes in a narrower window, and the
            // strip has its room.
            seen.push((place(&bar, "button panel ").map_or(0, |r| r.x), named, forms));
        }
        seen.sort_by_key(|&(end, ..)| std::cmp::Reverse(end));
        let mut order: Vec<_> = seen.into_iter().map(|(_, named, forms)| (named, forms)).collect();
        order.dedup();
        assert_eq!(order, [(true, true), (false, true), (false, false)]);
    }

    /// The page new work is written on has a tab after its project's, or
    /// after the button with them, and "+" follows it: in no width does one
    /// of them lie on another, with the window's own buttons at the end too.
    #[test]
    fn beside_the_page_of_new_work_nothing_in_the_strip_lies_on_another() {
        let mut glyphs = Glyphs::new(desktop::font::Font::monospaced(13.0).expect("monospaced font"), 1.0);
        for layout in ["", ":minimize,maximize,close"] {
            let mut bar = orbit();
            bar.frame = Some(Frame::from_layout(layout, false));
            bar.show_new_work(Some(Page { of: Some("orbit".into()), behind: false }));
            for width in (520..1200).step_by(5) {
                bar.lay_out((width, 800), 1.0);
                bar.measure(&mut glyphs);
                let mut places: Vec<Rect> = bar.tabs.items.iter().map(|item| item.rect).chain(bar.tabs.new).collect();
                places.extend(bar.tabs.actions.iter().map(|(_, r)| *r));
                places.sort_by_key(|r| r.x);
                assert!(bar.tabs.new.is_some() && bar.tabs.actions.iter().any(|(button, _)| *button == Button::Add), "{width}: {}", bar.describe());
                for two in places.windows(2) {
                    assert!(two[0].x + two[0].width <= two[1].x, "{} on {} in {width}: {}", two[0], two[1], bar.describe());
                }
            }
        }
    }

    /// While talking goes on into what is not in sight its sign has room
    /// between the tabs and the controls in every width, and nothing moves for
    /// it where that is there already.
    #[test]
    fn the_sign_of_what_is_talked_into_elsewhere_has_its_room_in_the_strip() {
        let mut glyphs = Glyphs::new(desktop::font::Font::monospaced(13.0).expect("monospaced font"), 1.0);
        let least = crate::app::voice::SIGN as i32;
        let places = |bar: &Bar| {
            let mut places: Vec<Rect> = bar.tabs.items.iter().map(|item| item.rect).chain(bar.tabs.new).collect();
            places.extend(bar.tabs.actions.iter().map(|(_, r)| *r));
            places.sort_by_key(|r| r.x);
            places
        };
        for page in [false, true] {
            let mut bar = orbit();
            bar.set_editor(Some("VS Code"));
            bar.show_form(Some(true));
            if page {
                bar.show_new_work(Some(Page { of: Some("orbit".into()), behind: false }));
            }
            let (mut stood, mut moved) = (0, 0);
            for width in (520..1800).step_by(10) {
                bar.talks_elsewhere(false);
                bar.lay_out((width, 800), 1.0);
                bar.measure(&mut glyphs);
                let (before, room) = (places(&bar), bar.strip_free().map_or(0, |r| r.width));
                assert!(bar.talks_elsewhere(true) && !bar.talks_elsewhere(true));
                let (after, free) = (places(&bar), bar.strip_free().unwrap_or_else(|| panic!("{width}: {}", bar.describe())));
                assert!(free.width >= least, "{free} in {width}: {}", bar.describe());
                assert!(after.iter().all(|r| r.x + r.width <= free.x || free.x + free.width <= r.x), "{free} in {width}: {}", bar.describe());
                if room >= least {
                    assert_eq!(before, after, "{width}");
                    stood += 1;
                } else {
                    moved += 1;
                }
            }
            assert!(stood > 20 && moved > 0, "{stood} {moved}");
        }
        // The list of a narrow window lies over it.
        let mut bar = orbit();
        bar.look_at(9);
        bar.talks_elsewhere(true);
        bar.lay_out((500, 800), 1.0);
        assert!(bar.narrow() && bar.strip_free().is_some());
        bar.peeking = true;
        bar.lay_out((500, 800), 1.0);
        assert_eq!(bar.strip_free(), None);
    }

    /// A tab narrower than the least, as beside many buttons in the
    /// narrowest window, has room for its name or for its cross.
    #[test]
    fn a_tab_too_narrow_for_both_says_its_name_until_the_pointer_is_on_it() {
        let mut bar = orbit();
        bar.lay_out((900, 800), 1.0);
        bar.measure(&mut Glyphs::new(desktop::font::Font::monospaced(13.0).expect("monospaced font"), 1.0));
        let mut drawn = |width: i32, pointed: bool| {
            bar.tabs.items[0].rect.width = width;
            let r = bar.tabs.items[0].rect;
            bar.pointer = pointed.then_some((f64::from(r.x + 12), f64::from(r.y + 12)));
            let (theme, mut marks) = (crate::app::theme::DARK, Vec::new());
            bar.tab_marks(&theme, &mut marks);
            let name = marks.iter().find_map(|mark| if let Mark::Label { x, width, .. } = mark { (*x == r.x + 32).then_some(*width) } else { None });
            let cross = bar.cross(r);
            (name.unwrap_or(0), marks.iter().any(|mark| matches!(mark, Mark::Icon { icon: Icon::Close, x, .. } if (cross.x..cross.x + cross.width).contains(x))))
        };
        assert!(matches!(drawn(120, false), (62.., true)));
        assert!(matches!(drawn(84, false), (26.., true)));
        assert!(matches!(drawn(62, false), (20.., false)), "{:?}", drawn(62, false));
        assert!(drawn(62, true).1);
    }

    #[test]
    fn the_action_says_how_it_stands_by_a_mark_only_while_it_runs_failed_or_did_its_work() {
        let mut bar = orbit();
        let body = r#"{"list":[{"id":"dev","name":"Dev Server","command":"npm run dev","icon":"play","key":1,"source":"own","on":true}],"last":"dev"}"#;
        let actions = crate::app::actions::Actions::read(body, &crate::json::parse(body).unwrap()).unwrap();
        bar.projects.actions = Some(std::collections::HashMap::from([("/code/orbit".to_owned(), actions)]));
        bar.set_editor(Some("VS Code"));
        bar.lay_out((1800, 800), 1.0);
        let theme = Theme::named("dark").unwrap();
        let icons = |bar: &Bar| -> Vec<Icon> {
            let run = place(bar, "button actions.run ").unwrap();
            let open = place(bar, "button actions.open-in ").unwrap();
            bar.marks(&theme).iter().filter_map(|mark| match mark {
                Mark::Icon { icon, x, .. } if (run.x..open.x + open.width).contains(x) => Some(*icon),
                _ => None,
            }).filter(|icon| *icon != Icon::Down).collect()
        };
        // Waiting to be run: its name alone, and Open In's.
        assert_eq!(icons(&bar), []);
        // Ended well: the tick in its ring, as a row that did its work.
        bar.facts.insert(5, Facts { id: 5, program: "action:dev".into(), exited: Some(0), ..Facts::default() });
        bar.projects.workspaces[0].terminals.push(5);
        bar.lay_out((1800, 800), 1.0);
        assert_eq!(icons(&bar), [Icon::Complete]);
        bar.facts.get_mut(&5).unwrap().exited = Some(256);
        bar.lay_out((1800, 800), 1.0);
        assert_eq!(icons(&bar), [Icon::Problem]);
        // The last one removed: what a press on it does, and no mark.
        bar.projects.actions = Some(std::collections::HashMap::from([("/code/orbit".to_owned(), crate::app::actions::Actions::default())]));
        bar.lay_out((1800, 800), 1.0);
        assert!(bar.describe().lines().any(|line| line.starts_with("button actions.run ") && line.ends_with(" Add Action…")), "{}", bar.describe());
        assert_eq!(icons(&bar), []);
    }

    #[test]
    fn the_action_says_the_port_its_server_has_in_the_room_the_strip_keeps_for_it() {
        let mut bar = orbit();
        let body = r#"{"list":[{"id":"dev","name":"Dev Server","command":"npm run dev","icon":"play","key":1,"source":"own","on":true}],"last":"dev"}"#;
        let actions = crate::app::actions::Actions::read(body, &crate::json::parse(body).unwrap()).unwrap();
        bar.projects.actions = Some(std::collections::HashMap::from([("/code/orbit".to_owned(), actions)]));
        bar.set_editor(Some("VS Code"));
        let mut glyphs = Glyphs::new(desktop::font::Font::monospaced(13.0).expect("monospaced font"), 1.0);
        let theme = Theme::named("dark").unwrap();
        let mark = |bar: &Bar| {
            let run = place(bar, "button actions.run ").unwrap();
            bar.marks(&theme).iter().find_map(|mark| match mark {
                Mark::Icon { icon, x, .. } if (run.x..run.x + run.width).contains(x) => Some(*icon),
                _ => None,
            })
        };
        // Where the strip folds, which is the same however the action stands.
        let mut folds = |bar: &mut Bar| {
            let folded = |width: &usize| {
                bar.lay_out((*width, 800), 1.0);
                bar.measure(&mut glyphs);
                place(bar, "button actions.run ").is_none()
            };
            (560..1800).step_by(10).filter(folded).collect::<Vec<_>>()
        };
        let waiting = folds(&mut bar);
        assert!(!waiting.is_empty());
        bar.facts.insert(5, Facts { id: 5, program: "action:dev".into(), ..Facts::default() });
        bar.projects.workspaces[0].terminals.push(5);
        assert_eq!(folds(&mut bar), waiting);
        bar.lay_out((1800, 800), 1.0);
        assert!(bar.describe().contains(" Dev Server running\n") && bar.actions_turn(), "{}", bar.describe());
        assert!(matches!(mark(&bar), Some(Icon::Spinner(_))));
        assert_eq!(bar.action_tip(Button::Run).unwrap(), "Dev Server is running: press to see it, restart or stop it");
        // Its server said an address: the port in place of "running", and
        // the arc no longer turns. Said again, nothing is placed anew.
        let ports = std::collections::HashMap::from([(5, 21340)]);
        assert!(bar.set_listening(ports.clone()));
        assert!(!bar.set_listening(ports));
        assert_eq!(folds(&mut bar), waiting);
        bar.lay_out((1800, 800), 1.0);
        let run = place(&bar, "button actions.run ").unwrap().width;
        assert!(bar.describe().contains(" Dev Server running 21340\n") && !bar.actions_turn(), "{}", bar.describe());
        assert_eq!(mark(&bar), Some(Icon::Play));
        assert_eq!(run, bar.px(8. + 22.) + bar.wide(Style::Message, "Dev Server · 21340") + bar.px(4.));
        assert_eq!(bar.action_tip(Button::Run).unwrap(), "Dev Server is running on port 21340: press to see it, restart or stop it");
        assert_eq!(bar.action_tip(Button::Folded).unwrap(), "Dev Server is running on port 21340 · Actions and Open In");
        // It failed: a port that nothing listens on any more is not said.
        bar.facts.get_mut(&5).unwrap().exited = Some(256);
        assert_eq!(folds(&mut bar), waiting);
        bar.lay_out((1800, 800), 1.0);
        assert!(bar.describe().contains(" Dev Server failed 1\n"), "{}", bar.describe());
    }

    #[test]
    fn short_names_leave_their_room_to_long_ones() {
        assert_eq!(fit(&[60, 200, 200], 300), [60, 120, 120]);
        assert_eq!(fit(&[60, 80], 300), [60, 80]);
        assert_eq!(fit(&[100, 100, 100], 120), [40, 40, 40]);
        assert!(fit(&[], 120).is_empty());
    }
}
