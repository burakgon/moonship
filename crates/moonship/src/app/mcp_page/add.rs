//! The form that adds servers: one field for what a server's page gives, and
//! under it what Moonship read there, a field for each part, to be looked at
//! and put right before it goes into the list. Of several servers a row
//! each. What is written in it stays until it is added or cancelled, also
//! while the form is put away and while the page is closed.
use super::fields::{Field, Fields};
use super::{Col, Ink, McpPage, Part, Spot, Zone};
use crate::app::{glyphs::Style, look, multiline::Editor, sidebar::Rect, theme::scale};
use crate::mcp_list::{self, Server, paste, told::Told};

/// How many lines the field for the text shows, few and as it is long.
const LINES: (i32, i32) = (3, 8);
/// A row of the form's servers, where its text says several.
const DRAFT: f64 = 34.;
/// The least room it has for its name and what is said of it beside each
/// other; with less they stand as in the list, one under the other.
const BESIDE: f64 = 300.;
pub const PLACEHOLDER: &str = "Paste what the server's page gives you";
const TAKES: &str = "A command, an address, a claude mcp add or codex mcp add line, or an mcpServers block.";

#[derive(Debug)]
pub struct Form {
    pub paste: Editor,
    /// What the text says, a server each.
    pub read: Vec<Draft>,
    /// Why nothing could be read, or why it was not added.
    pub said: Option<String>,
    /// Of several, the one whose parts are shown.
    pub open: Option<usize>,
    /// The computers it is to go to, by name: the one whose form it is until
    /// a person ticks another.
    pub on: Vec<String>,
    /// Those that were told of it and did not answer yet, each as often as an
    /// answer is to come; and what those said that took it not.
    going: Vec<String>,
    refused: Vec<(String, String)>,
}

/// The lists that a server of the form would go into, each with its
/// computer's name as a sentence says it; none for the form's own.
pub type There<'a> = [(Option<String>, &'a Told)];

/// A server the text says, and what a person made of it.
#[derive(Clone, Debug)]
pub struct Draft {
    pub fields: Fields,
    pub ticked: bool,
    /// Why the list cannot have it, in whole sentences.
    pub cannot: Option<String>,
    /// As the text said it.
    server: Server,
}

impl Draft {
    fn new(pasted: paste::Pasted) -> Draft {
        let cannot = pasted.objection();
        Draft { fields: Fields::of(&pasted.server, &pasted.missing), ticked: cannot.is_none(), cannot, server: pasted.server }
    }

    /// What a person changed of `old`, whose text said the same of it, is
    /// changed here too.
    fn go_on(&mut self, old: &Draft) {
        let (named, runs) = (self.server.name == old.server.name, self.server.runs == old.server.runs);
        // Another server altogether has nothing of it.
        if !named && !runs {
            return;
        }
        if named {
            self.fields.name.field = old.fields.name.field.clone();
        }
        if runs {
            self.fields.command.field = old.fields.command.field.clone();
            self.fields.url.field = old.fields.url.field.clone();
        }
        let said = |server: &Server, name: &str| server.values.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone());
        for row in &old.fields.rows {
            let name = row.held.clone().unwrap_or_else(|| row.name.text().to_owned());
            let (then, now) = (said(&old.server, &name), said(&self.server, &name));
            match self.fields.rows.iter().position(|new| new.held.as_ref() == Some(&name)) {
                // The text says it as it did: what was made of it holds.
                Some(at) if then == now || now.as_deref() == Some("") => self.fields.rows[at] = row.clone(),
                None if then.is_none() && !row.empty() => self.fields.rows.push(row.clone()),
                _ => {}
            }
        }
        self.ticked = self.cannot.is_none() && old.ticked;
    }
}

impl Form {
    pub fn new() -> Form {
        Form { paste: Editor::code(String::new()), read: Vec::new(), said: None, open: None, on: Vec::new(), going: Vec::new(), refused: Vec::new() }
    }

    /// It is on its way to `to`, each named as often as it answers.
    pub fn goes_to(&mut self, to: Vec<String>) {
        self.said = None;
        (self.going, self.refused) = (to, Vec::new());
    }

    /// Whether a computer is still to answer.
    pub fn goes(&self) -> bool {
        !self.going.is_empty()
    }

    /// Whether it waits for an answer of `computer`.
    pub fn waits_for(&self, computer: &str) -> bool {
        self.going.iter().any(|name| name == computer)
    }

    /// `computer` answered, with why it has it not. Whether the form is done
    /// with: each has it. Else it stays once all have answered, for those
    /// alone that refused it.
    pub fn answered(&mut self, computer: &str, why: Option<String>) -> bool {
        if let Some(at) = self.going.iter().position(|name| name == computer) {
            self.going.remove(at);
        }
        self.refused.extend(why.map(|why| (computer.to_owned(), why)));
        if self.goes() {
            return false;
        }
        if self.refused.is_empty() {
            return true;
        }
        let refused = std::mem::take(&mut self.refused);
        self.said = Some(refused.iter().map(|(_, why)| why.as_str()).collect::<Vec<_>>().join(" "));
        self.on = refused.into_iter().map(|(name, _)| name).collect();
        self.on.dedup();
        false
    }

    /// Whether there is anything in it to keep.
    pub fn written(&self) -> bool {
        !self.paste.field.value.trim().is_empty()
    }

    /// Reads the text anew after it changed. Why it could not be read is said
    /// after a paste or Return (`asked`), not under a hand that is typing.
    pub fn read(&mut self, asked: bool) {
        self.said = None;
        match paste::read(&self.paste.field.value) {
            Ok(pasted) => {
                let old = std::mem::take(&mut self.read);
                let alone = old.len() == 1 && pasted.len() == 1;
                self.read = pasted
                    .into_iter()
                    .map(|pasted| {
                        let mut draft = Draft::new(pasted);
                        if let Some(old) = old.iter().find(|old| alone || old.server.name == draft.server.name) {
                            draft.go_on(old);
                        }
                        draft
                    })
                    .collect();
                self.open = self.open.filter(|at| *at < self.read.len());
            }
            Err(why) => {
                if asked && self.written() {
                    self.said = Some(why);
                }
            }
        }
    }

    /// Whether what it shows is what its text says: a text that does not read
    /// leaves the parts that were read, out of sight.
    fn reads(&self) -> bool {
        !self.read.is_empty() && paste::read(&self.paste.field.value).is_ok()
    }

    /// The servers shown: none while the text does not read.
    pub fn drafts(&self) -> &[Draft] {
        if self.reads() { &self.read } else { &[] }
    }

    /// The one whose parts are shown.
    fn at(&self) -> Option<usize> {
        match self.read.len() {
            1 => Some(0),
            _ => self.open,
        }
    }

    pub fn fields(&self) -> Option<&Fields> {
        self.read.get(self.at()?).map(|draft| &draft.fields)
    }

    pub fn fields_mut(&mut self) -> Option<&mut Fields> {
        let at = self.at()?;
        self.read.get_mut(at).map(|draft| &mut draft.fields)
    }

    pub fn refuse(&mut self, why: String) {
        self.said = Some(why);
    }

    fn ticked(&self) -> usize {
        self.drafts().iter().filter(|draft| draft.ticked && draft.cannot.is_none()).count()
    }

    /// The words of the button that adds, and whether it can.
    pub fn button(&self) -> (String, bool) {
        match (self.drafts().len(), self.ticked()) {
            (0, _) => ("Add Server".into(), false),
            (1, ticked) => ("Add Server".into(), ticked == 1),
            (_, 0) => ("Add Servers".into(), false),
            (_, 1) => ("Add 1 Server".into(), true),
            (_, ticked) => (format!("Add {ticked} Servers"), true),
        }
    }

    /// No key of it stays readable.
    pub fn close_eyes(&mut self) {
        self.read.iter_mut().for_each(|draft| draft.fields.close_eyes(true));
    }

    /// Why the name of the server at `at` cannot be its own: it is taken in
    /// a list that it goes into, or by another of the form.
    fn taken(&self, at: usize, there: &There<'_>) -> Option<String> {
        let name = self.read.get(at)?.fields.name.text();
        let known = there.iter().find_map(|(place, told)| Some((place, &told.server(name)?.name)));
        let twice = || self.read[..at].iter().any(|other| other.ticked && other.fields.name.text().eq_ignore_ascii_case(name)).then(|| name.to_owned());
        let known = known.map(|(place, name)| place.as_ref().map_or_else(|| mcp_list::taken(name), |place| format!("{place} has a “{name}” already.")));
        known.or_else(|| twice().map(|name| format!("There are two called “{name}”: give one another name.")))
    }

    /// The servers ticked, or which one does not do, in which field, and why.
    pub fn servers(&self, there: &There<'_>) -> Result<Vec<Server>, (usize, Field, String)> {
        let mut servers = Vec::new();
        for (at, draft) in self.drafts().iter().enumerate().filter(|(_, draft)| draft.ticked && draft.cannot.is_none()) {
            servers.push(draft.fields.server().map_err(|(field, why)| (at, field, why))?);
            if let Some(why) = self.taken(at, there) {
                return Err((at, Field::Name, why));
            }
        }
        Ok(servers)
    }
}

impl McpPage {
    /// The form, in the detail's place `detail`; its foot at the bottom.
    pub(super) fn lay_out_form(&self, form: &Form, detail: Rect, bottom: i32, scale: f64, laid: &mut super::Laid) {
        let px = |n: f64| (n * scale).round() as i32;
        let Some(computer) = self.computer() else { return };
        let there = self.form_goes_into(form);
        // Its foot: over a rule, Add Server at the right and Cancel beside it.
        let foot = bottom - px(16. + scale::CONTROL_HIGH + 10.);
        let (words, can) = form.button();
        let adding = computer.adding();
        let words = if adding { "Adding…".to_owned() } else { words };
        let main_w = look::button_wide(&words, false, scale);
        let cancel_w = look::button_wide("Cancel", false, scale);
        let line = Rect { x: detail.x, y: foot + px(10.), width: detail.width, height: px(scale::CONTROL_HIGH) };
        let main = Rect { x: line.x + line.width - main_w, width: main_w, ..line };
        let cancel = Rect { x: main.x - px(8.) - cancel_w, width: cancel_w, ..line };
        laid.parts.push((Part::Rule, Rect { x: detail.x, y: foot, width: detail.width, height: px(1.).max(1) }, Zone::Fixed));
        // What is above it scrolls.
        let view = Rect { x: laid.detail_view.x, y: laid.detail_view.y, width: laid.detail_view.width, height: (foot - laid.detail_view.y).max(0) };
        laid.detail_view = view;
        let mut col = Col::new(laid, detail, detail.y - self.detail_top, Zone::Detail, scale);
        col.words("Add a Server", Style::Dialog, Ink::Label, 24.);
        col.y += px(6.);
        // The text. Its width inside is the field's, so its height is known
        // before it is laid out.
        let lines = Editor::code("\n".repeat(LINES.0 as usize - 1)).height(detail.width, scale);
        let most = Editor::code("\n".repeat(LINES.1 as usize - 1)).height(detail.width, scale);
        let high = crate::between(form.paste.height(detail.width, scale), lines, most);
        col.put(Part::Paste, Rect { x: col.x, y: col.y, width: col.width, height: high });
        col.y += high + px(6.);
        match &form.said {
            Some(why) => col.words(why, Style::Message, Ink::Red, 19.),
            None => col.words(TAKES, Style::Message, Ink::Third, 19.),
        }
        col.y += px(12.);
        let drafts = form.drafts();
        if let [draft] = drafts {
            self.lay_out_draft(&mut col, form, 0, draft, &there);
        } else if !drafts.is_empty() {
            let beside = col.width >= px(BESIDE);
            for (at, draft) in drafts.iter().enumerate() {
                let r = Rect { x: col.x, y: col.y, width: col.width, height: px(if beside { DRAFT } else { super::ROW }) };
                let name = draft.fields.name.text().to_owned();
                let (room, name_w) = ((r.width - px(36. + 30.)).max(0), super::wide(Style::Entry, &name, scale));
                // What is wrong is said whole, and what it runs as far as
                // there is room.
                let state = match draft.fields.missing() {
                    _ if draft.cannot.is_some() => Some(("Cannot be added".to_owned(), Ink::Third)),
                    _ if draft.ticked && form.taken(at, &there).is_some() => Some(("Its name is taken".to_owned(), Ink::Red)),
                    0 => None,
                    1 => Some(("1 value is missing".to_owned(), Ink::Orange)),
                    n => Some((format!("{n} values are missing"), Ink::Orange)),
                };
                let least = if beside { state.as_ref().map_or(room * 45 / 100, |(says, _)| super::wide(Style::Message, says, scale) + px(12.)) } else { 0 };
                let named = Rect { x: r.x + px(36.), width: name_w.min(room - least).max(0), ..r };
                let said = if beside { Rect { x: named.x + named.width + px(12.), width: (room - named.width - px(12.)).max(0), ..r } } else { Rect { width: room, ..named } };
                let whole = state.as_ref().map_or_else(|| draft.server.shown(), |(says, _)| says.clone());
                let (says, ink) = state.unwrap_or_else(|| (super::as_fits(&whole, Style::Message, said.width, scale), Ink::Third));
                if named.width < name_w || says != whole {
                    col.laid.tips.push((r, Zone::Detail, format!("{name} · {whole}")));
                }
                col.put(Part::Draft { at, name, named, says, said, beside, ink, open: form.open == Some(at) }, r);
                if draft.cannot.is_none() {
                    col.put(Part::Tick(at, draft.ticked), Rect { width: px(32.), ..r });
                }
                col.y += r.height + px(2.);
            }
            if let Some((at, draft)) = form.open.and_then(|at| Some((at, drafts.get(at)?))) {
                col.y += px(12.);
                self.lay_out_draft(&mut col, form, at, draft, &there);
            }
        }
        self.lay_out_ticks(&mut col, form);
        if !drafts.is_empty() && drafts.iter().any(|draft| draft.cannot.is_none()) {
            col.y += px(8.);
            let (it, its) = if drafts.len() == 1 { ("it", "its") } else { ("them", "their") };
            let starts = if drafts.len() == 1 { "it once" } else { "each once" };
            let on = self.places_of(&form.on);
            let there = if on.len() > 1 { " there" } else { "" };
            let on = if on.is_empty() { computer.place() } else { crate::versions::and(&on) };
            col.words(&format!("Every agent on {on} gets {it}, and Moonship starts {starts}{there} to see {its} tools."), Style::Message, Ink::Third, 19.);
        }
        col.end();
        laid.parts.push((Part::Button(Spot::Cancel, "Cancel".into(), look::Kind::Plain, adding), cancel, Zone::Fixed));
        laid.parts.push((Part::Button(Spot::Save, words, look::Kind::Main, adding || !can || form.on.is_empty()), main, Zone::Fixed));
    }

    /// The parts of one server of the form.
    fn lay_out_draft(&self, col: &mut Col, form: &Form, at: usize, draft: &Draft, there: &There<'_>) {
        if let Some(why) = &draft.cannot {
            col.words(why, Style::Quiet, Ink::Label, 20.);
            return;
        }
        let taken = form.taken(at, there);
        self.lay_out_name(col, &draft.fields, taken.as_deref());
        self.lay_out_runs(col, &draft.fields, false);
        self.lay_out_values(col, &draft.fields);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::text_field::TextField;

    fn form(text: &str) -> Form {
        let mut form = Form::new();
        form.paste.insert(text);
        form.read(true);
        form
    }

    fn write(form: &mut Form, field: Field, text: &str) {
        form.fields_mut().and_then(|fields| fields.typed_mut(field)).expect("a field").field = TextField::new(text.into(), false);
    }

    #[test]
    fn what_a_person_put_right_stays_as_the_text_goes_on() {
        let mut form = form("claude mcp add github -e GITHUB_TOKEN=<your token> -- npx server-github");
        assert_eq!(form.button(), ("Add Server".into(), true));
        write(&mut form, Field::Name, "hub");
        write(&mut form, Field::Value(0), "ghp_1234567890abcdef");
        assert!(form.fields_mut().is_some_and(|fields| fields.settle(0)));
        // A text that does not read meanwhile takes nothing away.
        form.paste.insert(" 'and");
        form.read(false);
        assert!(form.drafts().is_empty() && form.said.is_none());
        form.paste.insert(" more'");
        form.read(false);
        let servers = form.servers(&[]).expect("a server");
        assert_eq!(servers[0].name, "hub");
        assert_eq!(servers[0].values, [("GITHUB_TOKEN".to_owned(), "ghp_1234567890abcdef".to_owned())]);
        assert_eq!(servers[0].runs, mcp_list::Runs::Command(["npx", "server-github", "and more"].map(str::to_owned).to_vec()));
    }

    #[test]
    fn of_several_only_those_ticked_are_added() {
        let mut form = form(r#"{"mcpServers":{"a":{"command":"a-server"},"b":{"url":"https://b.example/mcp"},"c":{"type":"sse","url":"https://c.example/sse"}}}"#);
        assert_eq!(form.button(), ("Add 2 Servers".into(), true), "one the list cannot keep is not counted");
        form.read[0].ticked = false;
        assert_eq!(form.button(), ("Add 1 Server".into(), true));
        assert_eq!(form.servers(&[]).expect("one").iter().map(|server| server.name.as_str()).collect::<Vec<_>>(), ["b"]);
        form.read[1].ticked = false;
        assert_eq!(form.button(), ("Add Servers".into(), false));
    }

    #[test]
    fn a_name_that_is_taken_is_said() {
        let told = Told::parse(include_str!("../../../tests/data/mcp/every-state.json")).expect("a list");
        let mut form = form("https://mcp.linear.app/mcp");
        assert_eq!(form.servers(&[(None, &told)]).unwrap_err(), (0, Field::Name, "There is a “linear” in your list already.".into()));
        assert_eq!(form.servers(&[(Some("studio".into()), &told)]).unwrap_err().2, "studio has a “linear” already.");
        write(&mut form, Field::Name, "linear-2");
        assert_eq!(form.servers(&[(None, &told)]).expect("one")[0].name, "linear-2");
    }

    /// What one computer refuses is said for that one, and what is written
    /// stays for it; the others have it.
    #[test]
    fn a_form_stays_for_the_computer_that_refused_it() {
        let mut form = form("https://mcp.linear.app/mcp");
        form.on = ["local", "studio", "pc"].map(str::to_owned).to_vec();
        form.goes_to(form.on.clone());
        assert!(form.goes() && !form.answered("local", None) && !form.answered("studio", Some("studio: its list is full.".into())));
        assert!(form.waits_for("pc") && !form.answered("pc", None) && !form.goes());
        assert_eq!((form.said.as_deref(), form.on.as_slice()), (Some("studio: its list is full."), &["studio".to_owned()][..]));
        form.goes_to(form.on.clone());
        assert!(form.said.is_none() && form.answered("studio", None), "each has it now");
    }
}
