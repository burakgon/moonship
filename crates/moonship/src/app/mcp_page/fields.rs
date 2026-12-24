//! What says a server, in fields: its name, the command it is or the address
//! it is at, and its variables or headers as rows. The page of a server and
//! the form that adds one have the same ones. A field knows what it was
//! filled with, so what a person typed is told from what stands there, and
//! no answer that comes meanwhile writes over it.
use crate::app::text_field::TextField;
use crate::mcp_list::{self, Runs, Server, paste, shown, told::Entry};
use std::sync::atomic::{AtomicU32, Ordering};

/// A field of a server; of a row by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Command,
    Address,
    ValueName(usize),
    Value(usize),
}

impl Field {
    pub fn word(self) -> String {
        match self {
            Field::Name => "name".into(),
            Field::Command => "command".into(),
            Field::Address => "address".into(),
            Field::ValueName(at) => format!("value-name-{at}"),
            Field::Value(at) => format!("value-{at}"),
        }
    }
}

/// A number no other has: what a person writes in is known by it, wherever
/// an answer puts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Own(u32);

impl Default for Own {
    fn default() -> Own {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        Own(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// A field, and what it was last filled with.
#[derive(Clone, Debug, Default)]
pub struct Typed {
    pub field: TextField,
    filled: String,
    /// What is said while something else stands under what is typed here than
    /// when that was begun: another window changed it, or a shell.
    under: Option<String>,
}

impl Typed {
    pub fn of(text: &str) -> Typed {
        Typed { field: TextField::new(text.to_owned(), false), filled: text.to_owned(), under: None }
    }

    /// Whether a person wrote something there that is kept nowhere yet.
    pub fn typed(&self) -> bool {
        self.field.value != self.filled
    }

    /// What it says without the spaces round it.
    pub fn text(&self) -> &str {
        self.field.value.trim()
    }

    /// Filled anew: what was typed stays, until it is kept or taken back.
    pub fn fill(&mut self, text: &str) {
        if !self.typed() && self.field.value != text {
            self.field = TextField::new(text.to_owned(), false);
        }
        text.clone_into(&mut self.filled);
        self.under = self.under.take().filter(|_| self.typed());
    }

    /// The same where somebody else changed it: `why` says so of what is
    /// typed over something that is another now.
    fn fill_anew(&mut self, text: &str, why: Option<&str>) {
        if let Some(why) = why.filter(|_| self.typed() && self.filled != text) {
            self.under = Some(why.to_owned());
        }
        self.fill(text);
    }

    /// `sent` of it is kept: what was typed since is typed still.
    pub fn kept(&mut self, sent: &str) {
        sent.clone_into(&mut self.filled);
        self.under = None;
    }

    /// As it was filled: Esc.
    pub fn restore(&mut self) {
        self.field = TextField::new(self.filled.clone(), false);
        self.under = None;
    }
}

/// A variable or a header.
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub own: Own,
    /// Its name as it is kept, on its computer or in the form; none while it
    /// is typed.
    pub held: Option<String>,
    pub name: Typed,
    pub value: Typed,
    /// Its value, where it is known here.
    pub known: Option<String>,
    /// Dots stand for its value, but where its eye is open.
    pub hidden: bool,
    pub open: bool,
    /// Its text said that a value belongs there, and not which.
    pub missing: bool,
}

impl Row {
    /// One kept already: its value is dotted where `hidden`.
    fn held(name: &str, known: Option<&str>, hidden: bool) -> Row {
        let mut row = Row { held: Some(name.to_owned()), name: Typed::of(name), known: known.map(str::to_owned), hidden, ..Row::default() };
        row.value = Typed::of(row.shown());
        row
    }

    /// Whether nothing is typed in it.
    pub fn empty(&self) -> bool {
        self.held.is_none() && self.name.text().is_empty() && self.value.field.value.is_empty()
    }

    /// Whether dots stand in it now.
    pub fn dotted(&self) -> bool {
        self.hidden && !self.open && !self.missing && self.held.is_some()
    }

    /// What its value's field says while nothing is typed there.
    fn shown(&self) -> &str {
        if self.dotted() { "" } else { self.known.as_deref().unwrap_or_default() }
    }

    /// Its field after its eye, or what is known of it, changed.
    pub fn refill(&mut self) {
        let shown = self.shown().to_owned();
        self.value.fill(&shown);
    }

    /// The same as a new one, of which nothing is kept: `why` says what became
    /// of it.
    fn anew(mut self, why: &str) -> Row {
        (self.held, self.known, self.hidden, self.open) = (None, None, false, false);
        self.name.filled.clear();
        self.value.filled.clear();
        self.value.under = Some(why.to_owned());
        self
    }

    /// The value it has: the one typed, else the one known.
    fn value(&self) -> &str {
        if self.value.typed() { &self.value.field.value } else { self.known.as_deref().unwrap_or_default() }
    }
}

/// What was refused of a field, which stands under it.
type Refused = (Field, String);

#[derive(Clone, Debug, Default)]
pub struct Fields {
    pub own: Own,
    pub name: Typed,
    /// It is at an address; else it is a command.
    pub address: bool,
    pub command: Typed,
    pub url: Typed,
    /// The eye of the command or the address is open: a key in it shows.
    pub open: bool,
    pub rows: Vec<Row>,
    refused: Vec<Refused>,
}

impl Fields {
    /// Those of a server that a text said, `missing` the names whose values
    /// it left out.
    pub fn of(server: &Server, missing: &[String]) -> Fields {
        let mut fields = Fields { name: Typed::of(&server.name), address: server.is_address(), ..Fields::default() };
        match &server.runs {
            Runs::Command(words) => fields.command = Typed::of(&paste::line(words)),
            Runs::Address(address) => fields.url = Typed::of(address),
        }
        fields.rows = server
            .values
            .iter()
            .map(|(name, value)| {
                let missing = missing.contains(name);
                let mut row = Row { missing, ..Row::held(name, Some(value), server.hides(name, value)) };
                row.refill();
                row
            })
            .collect();
        fields
    }

    /// Those of a server of the list, as its computer told it whole.
    #[cfg(test)]
    pub fn told(entry: &Entry) -> Fields {
        let mut fields = Fields::default();
        fields.fill(entry, false);
        fields
    }

    /// What the computer tells now: what is being typed stays. Where it was
    /// changed `elsewhere`, a field with something typed over what is another
    /// now says so.
    pub fn fill(&mut self, entry: &Entry, elsewhere: bool) {
        let why = elsewhere.then(|| mcp_list::changed_elsewhere(&entry.name));
        let why = why.as_deref();
        self.name.fill_anew(&entry.name, why);
        // The other kind being written is not undone by an answer.
        if !(self.command.typed() || self.url.typed()) {
            self.address = !entry.url.is_empty();
        }
        self.command.fill_anew(&paste::line(&entry.command), why);
        self.url.fill_anew(&entry.url, why);
        let old = std::mem::take(&mut self.rows);
        // What was refused of a row goes where the row does.
        let refused: Vec<(Field, Option<Own>, String)> = std::mem::take(&mut self.refused)
            .into_iter()
            .map(|(field, why)| {
                let row = if let Field::ValueName(at) | Field::Value(at) = field { old.get(at) } else { None };
                (field, row.map(|row| row.own), why)
            })
            .collect();
        let (mut held, typed): (Vec<Row>, Vec<Row>) = old.into_iter().partition(|row| row.held.is_some());
        for (name, value) in &entry.values {
            let row = match held.iter().position(|row| row.held.as_ref() == Some(name)) {
                Some(at) => {
                    let mut row = held.remove(at);
                    row.name.fill(name);
                    row.hidden = value.is_none();
                    // One that is hidden is known by its eye alone.
                    row.known = value.clone().or(row.known.filter(|_| row.open));
                    row.open &= row.hidden && row.known.is_some();
                    let shown = row.shown().to_owned();
                    row.value.fill_anew(&shown, why);
                    row
                }
                None => Row::held(name, value.as_deref(), value.is_none()),
            };
            self.rows.push(row);
        }
        // One that was taken away elsewhere while something is typed in it is
        // to be added anew.
        if let Some(why) = why {
            self.rows.extend(held.into_iter().filter(|row| row.name.typed() || row.value.typed()).map(|row| row.anew(why)));
        }
        self.rows.extend(typed);
        for (field, own, why) in refused {
            let at = own.and_then(|own| self.rows.iter().position(|row| row.own == own));
            let field = match (field, at) {
                (Field::ValueName(_), Some(at)) => Field::ValueName(at),
                (Field::Value(_), Some(at)) => Field::Value(at),
                (Field::ValueName(_) | Field::Value(_), None) => continue,
                (field, _) => field,
            };
            self.refused.push((field, why));
        }
    }

    /// Whether a row or a field has something typed over what somebody else
    /// changed meanwhile. That is put back by Return alone, not by leaving it.
    pub fn over_another(&self, field: Field) -> bool {
        let over = |typed: &Typed| typed.under.is_some();
        match field {
            Field::ValueName(at) | Field::Value(at) => self.rows.get(at).is_some_and(|row| over(&row.name) || over(&row.value)),
            field => self.typed(field).is_some_and(over),
        }
    }

    pub fn typed(&self, field: Field) -> Option<&Typed> {
        match field {
            Field::Name => Some(&self.name),
            Field::Command => Some(&self.command),
            Field::Address => Some(&self.url),
            Field::ValueName(at) => self.rows.get(at).map(|row| &row.name),
            Field::Value(at) => self.rows.get(at).map(|row| &row.value),
        }
    }

    pub fn typed_mut(&mut self, field: Field) -> Option<&mut Typed> {
        match field {
            Field::Name => Some(&mut self.name),
            Field::Command => Some(&mut self.command),
            Field::Address => Some(&mut self.url),
            Field::ValueName(at) => self.rows.get_mut(at).map(|row| &mut row.name),
            Field::Value(at) => self.rows.get_mut(at).map(|row| &mut row.value),
        }
    }

    /// Whether anything in it was typed and is kept nowhere.
    pub fn any_typed(&self) -> bool {
        self.name.typed() || self.command.typed() || self.url.typed() || self.rows.iter().any(|row| row.held.is_none() && !row.empty() || row.held.is_some() && (row.name.typed() || row.value.typed()))
    }

    /// The field of what it runs.
    pub fn runs(&self) -> Field {
        if self.address { Field::Address } else { Field::Command }
    }

    /// The command or the address with dots for each key in it, as it shows
    /// while nobody writes there and its eye is closed. None without a key.
    pub fn dotted(&self) -> Option<String> {
        if self.address {
            return shown::address_with_dots(self.url.text());
        }
        let text = self.command.text();
        // One that is not whole yet by its spaces.
        let words = paste::words(text).unwrap_or_else(|| text.split_whitespace().map(str::to_owned).collect());
        shown::command_with_dots(&words).map(|words| paste::line(&words))
    }

    /// Whether `field` has an eye, and whether that is open.
    pub fn eye(&self, field: Field) -> Option<bool> {
        match field {
            Field::Value(at) => self.rows.get(at).filter(|row| row.hidden && row.held.is_some()).map(|row| row.open),
            field if field == self.runs() => self.dotted().map(|_| self.open),
            _ => None,
        }
    }

    /// No value stays readable. What only its computer keeps is asked for
    /// again as its eye is opened; in the form it stands nowhere else.
    pub fn close_eyes(&mut self, forming: bool) {
        self.open = false;
        for row in self.rows.iter_mut().filter(|row| row.open) {
            row.open = false;
            row.known = row.known.take().filter(|_| forming);
            row.refill();
        }
    }

    /// What there is to say of what is typed in a field: why it cannot be
    /// kept, or that something else stands there by now.
    pub fn refused(&self, field: Field) -> Option<&str> {
        let refused = self.refused.iter().find(|(of, _)| *of == field).map(|(_, why)| why.as_str());
        refused.or_else(|| self.typed(field)?.under.as_deref())
    }

    pub fn refuse(&mut self, field: Field, why: impl Into<String>) {
        self.clear(field);
        self.refused.push((field, why.into()));
    }

    /// Nothing is refused of it any more: it is written in again.
    pub fn clear(&mut self, field: Field) {
        self.refused.retain(|(of, _)| *of != field);
    }

    /// The row in which the next one is typed, made where there is none.
    pub fn blank(&mut self) -> usize {
        match self.rows.iter().position(Row::empty) {
            Some(at) => at,
            None => {
                self.rows.push(Row::default());
                self.rows.len() - 1
            }
        }
    }

    /// Whether dots stand for `value` of `name` in the form.
    pub fn hides(&self, name: &str, value: &str) -> bool {
        !value.is_empty() && !mcp_list::refers(value) && (self.address || crate::profiles::hidden(name, value))
    }

    /// The row called `name`, but for the one at `but`: headers are the same
    /// in capitals.
    pub fn named(&self, name: &str, but: usize) -> Option<usize> {
        self.rows.iter().enumerate().position(|(at, row)| at != but && row.held.as_deref().is_some_and(|held| if self.address { held.eq_ignore_ascii_case(name) } else { held == name }))
    }

    /// The row of `name`: the one that has it, else a new one that says it.
    pub fn row_of(&self, name: &str) -> Option<usize> {
        self.named(name, usize::MAX).or_else(|| self.rows.iter().position(|row| row.held.is_none() && row.name.text() == name))
    }

    /// Why the list would not take this variable or header.
    pub fn wrong(&self, name: &str, value: &str) -> Option<String> {
        let runs = if self.address { Runs::Address("https://example.com".into()) } else { Runs::Command(vec!["program".into()]) };
        let mut server = Server::new("server", runs);
        server.values.push((name.to_owned(), value.trim().to_owned()));
        server.check().err()
    }

    /// In the form a row is kept as it is left: what was typed is known, and
    /// dotted where it looks like a key.
    pub fn settle(&mut self, at: usize) -> bool {
        let Some(row) = self.rows.get(at) else { return true };
        let (name, value) = (row.name.text().to_owned(), row.value().trim().to_owned());
        if row.empty() {
            return true;
        }
        if name.is_empty() {
            self.refuse(Field::ValueName(at), if self.address { "A header needs a name, as Authorization." } else { "A variable needs a name, as API_KEY." });
            return false;
        }
        if self.named(&name, at).is_some() {
            self.refuse(Field::ValueName(at), format!("{name} is set already: give it its value in its own row."));
            return false;
        }
        let hidden = self.hides(&name, &value);
        self.clear(Field::ValueName(at));
        self.clear(Field::Value(at));
        let row = &mut self.rows[at];
        row.missing &= value.is_empty();
        *row = Row { own: row.own, missing: row.missing, open: row.open, ..Row::held(&name, Some(&value), hidden) };
        row.refill();
        true
    }

    /// The server the form says, or the field that does not do and why.
    pub fn server(&self) -> Result<Server, Refused> {
        mcp_list::check_name(self.name.text()).map_err(|why| (Field::Name, why))?;
        let runs = if self.address {
            let address = self.url.text();
            if paste::ends_in_sse(address) {
                return Err((Field::Address, paste::OLD_ADDRESS.into()));
            }
            Runs::Address(address.to_owned())
        } else {
            Runs::Command(command(self.command.text()).map_err(|why| (Field::Command, why))?)
        };
        let mut server = Server::new(self.name.text(), runs);
        server.check().map_err(|why| (self.runs(), why))?;
        for (at, row) in self.rows.iter().enumerate().filter(|(_, row)| !row.empty()) {
            let value = row.value().trim();
            if row.missing && value.is_empty() {
                return Err((Field::Value(at), format!("{} has no value yet.", row.name.text())));
            }
            server.values.push((row.name.text().to_owned(), value.to_owned()));
            server.check().map_err(|why| (Field::ValueName(at), why))?;
        }
        Ok(server)
    }

    /// How many values are asked for and not given.
    pub fn missing(&self) -> usize {
        self.rows.iter().filter(|row| row.missing && row.value().trim().is_empty()).count()
    }
}

/// The words of a command as a person writes it in its field.
pub fn command(line: &str) -> Result<Vec<String>, String> {
    match paste::words(line) {
        Some(words) if !words.is_empty() => Ok(words),
        Some(_) => Err("A command begins with its program.".into()),
        None => Err("This is not one command: a quote in it is not closed, or a second command follows.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(json: &str) -> Entry {
        Entry::parse(json).expect("an entry")
    }

    #[test]
    fn an_answer_writes_over_nothing_that_was_typed() {
        let told = r#"{"name":"github","revision":3,"command":["npx","-y","server"],"values":[{"name":"TOKEN","hidden":true},{"name":"HOST","value":"a"}]}"#;
        let mut fields = Fields::told(&entry(told));
        assert_eq!((fields.command.text(), fields.rows.len()), ("npx -y server", 2));
        assert!(fields.rows[0].dotted() && !fields.rows[1].dotted() && !fields.any_typed());
        fields.name.field = TextField::new("hub".into(), false);
        fields.rows[1].value.field = TextField::new("b".into(), false);
        let at = fields.blank();
        fields.rows[at].name.field = TextField::new("NEW".into(), false);
        let later = r#"{"name":"github","revision":4,"command":["npx","server"],"values":[{"name":"HOST","value":"c"}]}"#;
        fields.fill(&entry(later), false);
        assert_eq!((fields.name.text(), fields.command.text()), ("hub", "npx server"));
        let rows: Vec<(&str, &str)> = fields.rows.iter().map(|row| (row.name.text(), row.value.text())).collect();
        assert_eq!(rows, [("HOST", "b"), ("NEW", "")]);
        assert!(fields.any_typed());
        // Esc takes it back to what is there now.
        fields.rows[0].value.restore();
        assert_eq!(fields.rows[0].value.text(), "c");
    }

    /// What was typed over something that another window changed meanwhile was
    /// kept over it without a word, and a value typed for a variable that was
    /// taken away there was lost with its row.
    #[test]
    fn what_is_typed_over_a_change_from_elsewhere_says_so() {
        let write = |typed: &mut Typed, text: &str| typed.field = TextField::new(text.into(), false);
        let told = r#"{"name":"github","revision":3,"command":["npx","server"],"values":[{"name":"TOKEN","value":"a"},{"name":"HOST","value":"b"},{"name":"PORT","value":"1"}]}"#;
        let mut fields = Fields::told(&entry(told));
        write(&mut fields.command, "npx mine");
        write(&mut fields.rows[0].value, "mine");
        write(&mut fields.rows[1].value, "mine");
        write(&mut fields.rows[2].value, "mine");
        fields.refuse(Field::Value(2), "no port");
        // The same again: nothing to say.
        fields.fill(&entry(told), false);
        assert!(fields.refused(Field::Command).is_none() && !fields.over_another(Field::Command) && !fields.over_another(Field::Value(0)));
        let elsewhere = "github was changed elsewhere. This is how it is now.";
        let later = r#"{"name":"github","revision":5,"command":["npx","theirs"],"values":[{"name":"HOST","value":"theirs"},{"name":"PORT","value":"1"}]}"#;
        fields.fill(&entry(later), true);
        assert_eq!((fields.command.text(), fields.refused(Field::Command)), ("npx mine", Some(elsewhere)));
        assert!(fields.refused(Field::Name).is_none());
        // By its name now: one changed there, one that was not, and one that
        // went, which would be added anew.
        let rows: Vec<_> = (0..fields.rows.len()).map(|at| (fields.rows[at].held.as_deref(), fields.rows[at].name.text(), fields.rows[at].value.text(), fields.refused(Field::Value(at)), fields.over_another(Field::ValueName(at)))).collect();
        assert_eq!(rows, [(Some("HOST"), "HOST", "mine", Some(elsewhere), true), (Some("PORT"), "PORT", "mine", Some("no port"), false), (None, "TOKEN", "mine", Some(elsewhere), true)]);
        // It stands there while more is typed, and after another answer.
        fields.clear(Field::Command);
        write(&mut fields.command, "npx mine too");
        fields.fill(&entry(later), false);
        assert!(fields.refused(Field::Command) == Some(elsewhere) && fields.over_another(Field::Command));
        // Kept, or taken back, there is nothing more to say.
        fields.command.kept("npx mine too");
        fields.rows[0].value.restore();
        assert_eq!((fields.refused(Field::Command), fields.rows[0].value.text(), fields.refused(Field::Value(0))), (None, "theirs", None));
        // Somebody else wrote the same.
        write(&mut fields.command, "npx theirs");
        fields.fill(&entry(later), true);
        assert!(!fields.command.typed() && fields.refused(Field::Command).is_none());
    }

    #[test]
    fn an_open_eye_stays_open_and_a_value_told_no_more_goes() {
        let told = r#"{"name":"a","revision":1,"url":"https://a.example/mcp","values":[{"name":"Authorization","hidden":true}]}"#;
        let mut fields = Fields::told(&entry(told));
        let row = &mut fields.rows[0];
        (row.known, row.open) = (Some("Bearer x".into()), true);
        row.refill();
        assert_eq!(row.value.text(), "Bearer x");
        fields.fill(&entry(told), false);
        assert_eq!(fields.rows[0].value.text(), "Bearer x");
        fields.rows[0].open = false;
        fields.rows[0].refill();
        fields.fill(&entry(told), false);
        assert!(fields.rows[0].known.is_none() && fields.rows[0].dotted());
        assert_eq!(fields.rows[0].value.text(), "");
    }

    #[test]
    fn a_form_says_which_field_does_not_do() {
        let pasted = paste::read("claude mcp add github -e GITHUB_TOKEN=<your token> -e HOST=git.example -- npx -y server-github").expect("read");
        let mut fields = Fields::of(&pasted[0].server, &pasted[0].missing);
        assert_eq!(fields.server().unwrap_err(), (Field::Value(0), "GITHUB_TOKEN has no value yet.".into()));
        assert_eq!(fields.missing(), 1);
        fields.rows[0].value.field = TextField::new("ghp_1234567890abcdef".into(), false);
        assert!(fields.settle(0));
        assert!(fields.rows[0].dotted() && fields.missing() == 0, "a key given is dotted as it is left");
        let server = fields.server().expect("a server");
        assert_eq!(server.values, [("GITHUB_TOKEN".to_owned(), "ghp_1234567890abcdef".to_owned()), ("HOST".to_owned(), "git.example".to_owned())]);
        fields.name.field = TextField::new("git hub".into(), false);
        assert_eq!(fields.server().unwrap_err().0, Field::Name);
        fields.name.field = TextField::new("hub".into(), false);
        fields.command.field = TextField::new("npx 'open".into(), false);
        assert_eq!(fields.server().unwrap_err().0, Field::Command);
        let at = fields.blank();
        fields.rows[at].name.field = TextField::new("HOST".into(), false);
        assert!(!fields.settle(at));
        assert!(fields.refused(Field::ValueName(at)).is_some_and(|why| why.contains("set already")));
    }
}
