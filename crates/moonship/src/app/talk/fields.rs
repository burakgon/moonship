//! A form of an MCP server (0.52). Its fields stand on one card as several
//! questions of an agent do, each in its turn: one goes through them, back and
//! forth, by the same keys, and reads what stands in all of them in the row at
//! the card's foot before they go. Over the buttons stands what a field takes,
//! and in its place why what was written there is not that: at once where no
//! more letters mend it, else once one tried to go on. One that is not needed
//! may stay empty, and what the server put in goes only once it was in sight.

use super::asking::Asking;
use super::beside::TWICE;
use super::question::Own;
use super::view::Talk;
use crate::app::multiline::Editor;
use crate::chat::form;
use crate::chat::js::J;
use crate::tasks::schedule::{self, Clock, Local, Zone};
use std::time::Instant;

/// What the no to all of it is called.
pub(super) const DECLINE: &str = "Decline";
const DECLINES: &str = "decline";
/// What the card says before one is given over what was filled in.
const ONCE_MORE: &str = "Press Decline once more: what you filled in is gone with it.";
const NEEDED: &str = "This is needed.";

/// Where a person is in a form, beside what is chosen and written for each
/// field as for a question.
#[derive(Debug, Default, Clone)]
pub struct Fields {
    /// As the server told them; none of any other card.
    of: Vec<J>,
    /// Which of them were in sight.
    seen: Vec<bool>,
    /// The one that a person tried to leave with what does not fit it.
    tried: Option<usize>,
    /// Something was chosen or written since it came; and when Decline was
    /// pressed over that.
    touched: bool,
    declines: Option<Instant>,
}

/// Whether `ask` is a form of a server's with something to fill in.
pub(super) fn has(ask: &J) -> bool {
    ask.str("asks") == Some(form::FORM) && !ask.arr("fields").is_empty()
}

fn kind(field: &J) -> &str {
    field.str("type").unwrap_or_default()
}

/// Its choices, each by its id and its name; none where it is written.
fn choices(field: &J) -> Vec<(String, String)> {
    match kind(field) {
        "yes" => vec![("yes".to_owned(), "Yes".to_owned()), ("no".to_owned(), "No".to_owned())],
        "one" | "many" => field.arr("choices").iter().filter_map(|choice| Some((choice.str("id")?.to_owned(), choice.str("name")?.to_owned()))).collect(),
        _ => vec![],
    }
}

/// A server's words stand as they are: none of their signs is a mark.
fn unmarked(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for c in words.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The questions that stand for the fields of the form `ask`: while it is
/// open under the server's words, and once it was filled in only those that
/// got something, each by its name.
pub(super) fn questions(ask: &J, open: bool) -> Vec<J> {
    let given = |field: &&J| open || ask.get("answer").and_then(|answer| answer.get("form")?.get(field.str("id")?)).is_some();
    let question = |field: &J| {
        let part = |key: &str| field.str(key).unwrap_or_default();
        let name = part("name");
        let named = format!("**{}**{}", unmarked(name.trim()), if field.flag("needed") { " · needed" } else { "" });
        let title = if open { [unmarked(ask.str("title").unwrap_or_default()), named, unmarked(part("about"))].into_iter().filter(|part| !part.trim().is_empty()).collect::<Vec<_>>().join("\n\n") } else { unmarked(name) };
        let choices: Vec<J> = choices(field).into_iter().map(|(id, name)| J::obj().with("id", id).with("name", unmarked(&name)).with("plain", name)).collect();
        let question = J::obj().with("id", part("id")).with("title", title).with("header", name).with("about", part("about"));
        let question = if kind(field) == "many" { question.with("many", true) } else { question };
        if choices.is_empty() { question.with("own", true) } else { question.with("choices", choices) }
    };
    ask.arr("fields").iter().filter(given).map(question).collect()
}

/// What was filled in, as the answers to those questions.
pub(super) fn answers(ask: &J) -> Option<J> {
    let form = ask.get("answer")?.get("form")?;
    let mut answers = J::obj();
    for field in ask.arr("fields") {
        let Some((id, value)) = field.str("id").and_then(|id| Some((id, form.get(id)?))) else { continue };
        answers.set(id, stands(field, value));
    }
    Some(answers)
}

/// A value of `field` as it stands on the card: the ids of what is chosen, or
/// the words in it.
fn stands(field: &J, value: &J) -> Vec<J> {
    match value {
        J::Arr(all) => all.clone(),
        J::Bool(yes) => vec![J::from(if *yes { "yes" } else { "no" })],
        J::Num(_) => vec![J::from(value.text())],
        J::Str(words) if kind(field) == "time" => vec![J::from(as_here(words))],
        value => vec![value.clone()],
    }
}

/// What it takes, as the card says it while nothing else is to be said; none
/// where its choices, or any words, are all there is to it.
fn takes(field: &J) -> Option<String> {
    let bound = |key: &str| field.num(key).map(|bound| J::from(bound).text());
    let within = |what: &str, (least, most): (Option<String>, Option<String>)| match (least, most) {
        (Some(least), Some(most)) => format!("{what} from {least} to {most}."),
        (Some(least), None) => format!("{what}, at least {least}."),
        (None, Some(most)) => format!("{what}, at most {most}."),
        (None, None) => format!("{what}."),
    };
    let (least, most) = (bound("least"), bound("most"));
    Some(match kind(field) {
        "number" => within("A number", (bound("min"), bound("max"))),
        "whole" => within("A whole number", (bound("min"), bound("max"))),
        "email" => "An email address, such as ada@example.com.".to_owned(),
        "address" => "An address with how it begins, such as https://example.com.".to_owned(),
        "date" => "A day, such as 2027-01-04.".to_owned(),
        "time" => "A day and a time of it here, such as 2027-01-04 09:30.".to_owned(),
        "many" => match (least, most) {
            (Some(least), Some(most)) => format!("Choose {least} to {most}."),
            (Some(least), None) => format!("Choose at least {least}."),
            (None, Some(most)) => format!("Choose at most {most}."),
            (None, None) => "Choose as many as you like.".to_owned(),
        },
        "one" | "yes" => return None,
        _ => {
            let letters = |count: &str| format!("{count} letter{}", if count == "1" { "" } else { "s" });
            match (least, most) {
                (Some(least), Some(most)) => format!("{least} to {}.", letters(&most)),
                (Some(least), None) => format!("At least {}.", letters(&least)),
                (None, Some(most)) => format!("At most {}.", letters(&most)),
                (None, None) => return None,
            }
        }
    })
}

/// What `words` and what was `chosen` are for `field`: nothing where it stays
/// empty, or why they do not fit it.
fn value(field: &J, chosen: &[String], words: &str) -> Result<Option<J>, String> {
    let words = words.trim();
    let given = match kind(field) {
        "one" => chosen.first().map(|id| J::from(id.as_str())),
        "yes" => chosen.first().map(|id| J::from(id == "yes")),
        "many" => (!chosen.is_empty()).then(|| J::Arr(chosen.iter().map(|id| J::from(id.as_str())).collect())),
        _ if words.is_empty() => None,
        of @ ("number" | "whole") => Some(J::from(number(words, of == "whole")?)),
        "date" => Some(J::from(day(words)?)),
        "time" => Some(J::from(moment(words, &Local)?)),
        _ => Some(J::from(words)),
    };
    let Some(given) = given else { return if field.flag("needed") { Err(NEEDED.to_owned()) } else { Ok(None) } };
    // The rest the chat's program looks at as well, in the same words.
    let id = field.str("id").unwrap_or_default();
    let alone = J::obj().with("fields", vec![field.clone()]);
    match form::content(&alone, &J::obj().with(id, given.clone())) {
        Ok(_) => Ok(Some(given)),
        Err(why) => Err(why.strip_prefix(&format!("{}: ", field.str("name").unwrap_or_default())).unwrap_or(&why).to_owned()),
    }
}

/// Whether what does not fit does so however much more is written or chosen.
fn never(field: &J, chosen: &[String], words: &str) -> bool {
    let words = words.trim();
    let most = |key: &str, count: usize| field.num(key).is_some_and(|most| count as f64 > most);
    match kind(field) {
        of @ ("number" | "whole") => match number(words, of == "whole") {
            Ok(number) => field.num("max").is_some_and(|max| number > max && max >= 0.) || field.num("min").is_some_and(|min| number < min && min <= 0.),
            Err(_) => !words.trim_start_matches(['-', '+']).trim_start_matches(['.', ',']).is_empty(),
        },
        "many" => most("most", chosen.len()),
        "one" | "yes" | "email" | "address" | "date" | "time" => false,
        _ => most("most", words.chars().count()),
    }
}

/// A number with its thousands set apart, `1,500` or `1 500 000.5`, without
/// what parts them, and whether it could be read as a small one with a part
/// behind it as well.
fn thousands(words: &str) -> Option<(String, bool)> {
    let digits = words.strip_prefix(['-', '+']).unwrap_or(words);
    let signs: Vec<char> = digits.chars().filter(|c| !c.is_ascii_digit()).collect();
    let last = *signs.last()?;
    if !signs.iter().all(|c| matches!(c, '.' | ',' | '\'' | '’' | ' ' | '\u{a0}' | '\u{202f}')) {
        return None;
    }
    let mut groups: Vec<&str> = digits.split(|c: char| !c.is_ascii_digit()).collect();
    // Behind the last of the thousands may stand a part of one.
    let part = if matches!(last, '.' | ',') && (last != signs[0] || groups.last().is_some_and(|group| group.len() != 3)) { groups.pop() } else { None };
    let first = groups.first()?;
    let fits = groups.len() > 1 && (1..=3).contains(&first.len()) && !first.starts_with('0') && groups[1..].iter().all(|group| group.len() == 3) && part.is_none_or(|part| !part.is_empty());
    let sign = if words.starts_with('-') { "-" } else { "" };
    fits.then(|| (format!("{sign}{}{}", groups.concat(), part.map_or(String::new(), |part| format!(".{part}"))), part.is_none() && signs.len() == 1 && matches!(last, '.' | ',')))
}

/// The number `words` say, "2,5" too, or how it is to be written: "1,500" is
/// fifteen hundred to one person and one and a half to another, and nobody
/// would see which of them went.
fn number(words: &str, whole: bool) -> Result<f64, String> {
    if let Some((plain, small)) = thousands(words) {
        let shown = |number: &str| number.parse::<f64>().map_or_else(|_| number.to_owned(), |number| J::from(number).text());
        let (plain, small) = (shown(&plain), (small && !whole).then(|| shown(&words.replace(',', "."))));
        return Err(small.map_or_else(|| format!("Write it as {plain}."), |small| format!("This can be read as {plain} or as {small}. Write one of them.")));
    }
    let plain = words.replace(',', ".");
    let begins = plain.trim_start_matches(['-', '+']).starts_with(|c: char| c.is_ascii_digit() || c == '.');
    plain.parse::<f64>().ok().filter(|number| begins && number.is_finite()).ok_or_else(|| "This is no number.".to_owned())
}

/// The day `words` say, as it is told: the year first, or as "4.1.2027".
fn day(words: &str) -> Result<String, String> {
    let parts: Vec<&str> = words.split(['-', '/', '.']).map(str::trim).collect();
    let digits = parts.iter().all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    let told = match parts.as_slice() {
        [year, month, day] if digits && year.len() == 4 => format!("{year}-{month:0>2}-{day:0>2}"),
        [day, month, year] if digits && year.len() == 4 && words.matches('.').count() == 2 => format!("{year}-{month:0>2}-{day:0>2}"),
        // Which of the two is the month nobody could tell.
        [_, _, year] if digits && year.len() == 4 => return Err("Write the year first, such as 2027-01-04.".to_owned()),
        _ => String::new(),
    };
    if told.len() == 10 && schedule::parse_date(&told).is_some() { Ok(told) } else { Err("This is no date.".to_owned()) }
}

/// The moment `words` say, as it is told with its zone: this computer's, where
/// they name none.
fn moment(words: &str, zone: &dyn Zone) -> Result<String, String> {
    const NONE: &str = "This is no day with a time.";
    let words = words.trim();
    let Some((date, time)) = words.split_once(['T', 't', ' ']) else {
        return Err(if day(words).is_ok() { "Write the time after the day, such as 2027-01-04 09:30." } else { NONE }.to_owned());
    };
    let (date, time) = (day(date).map_err(|_| NONE.to_owned())?, time.trim());
    // Where it names its zone it is told as it stands.
    let named = time.find(['Z', 'z', '+', '-']).map(|at| (time[..at].trim_end(), time[at..].to_ascii_uppercase()));
    let (clock, named) = named.map_or((time, None), |(clock, named)| (clock, Some(named)));
    let (minutes, seconds) = if clock.matches(':').count() == 2 { clock.rsplit_once(':').unwrap_or((clock, "")) } else { (clock, "00") };
    let (Some(clock), Some(on), true) = (Clock::parse(minutes), schedule::parse_date(&date), seconds.len() == 2 && seconds.bytes().all(|b| b.is_ascii_digit()) && seconds < "60") else { return Err(NONE.to_owned()) };
    let named = named.unwrap_or_else(|| {
        let east = zone.offset(schedule::instant_of(zone, on, clock)) / 60;
        format!("{}{:02}:{:02}", if east < 0 { '-' } else { '+' }, east.abs() / 60, east.abs() % 60)
    });
    let told = format!("{date}T{}:{seconds}{named}", clock.text());
    if crate::usage::rfc3339(&told).is_some() { Ok(told) } else { Err(NONE.to_owned()) }
}

/// A moment as it was told, in the words one would write it in here; one of
/// another zone as it is.
fn as_here(told: &str) -> String {
    let here = told.get(..10).zip(told.get(11..16)).map(|(day, time)| format!("{day} {time}"));
    here.filter(|here| moment(here, &Local).as_deref() == Ok(told)).unwrap_or_else(|| told.to_owned())
}

impl Fields {
    /// As `kept` on the disk by a window that closed, of so many; those of
    /// no form where it has none.
    pub(super) fn kept(kept: Option<&J>, count: usize) -> Fields {
        let Some((of, seen)) = kept.map(|kept| (kept.arr("of").to_vec(), kept.arr("seen"))).filter(|(of, _)| of.len() == count) else { return Fields::default() };
        let seen = (0..count).map(|n| matches!(seen.get(n), Some(J::Bool(true)))).collect();
        Fields { of, seen, touched: true, ..Fields::default() }
    }

    /// As they are kept there.
    pub(super) fn told(&self) -> J {
        J::obj().with("of", self.of.clone()).with("seen", J::Arr(self.seen.iter().map(|seen| J::from(*seen)).collect()))
    }

    /// Whether its person chose or wrote something in them.
    pub(super) fn touched(&self) -> bool {
        self.touched
    }
}

impl Asking {
    /// A form of a server's has its fields here; with nothing filled in yet
    /// what the server put in stands in them.
    pub(super) fn takes_form(&mut self, ask: &J) {
        if !has(ask) {
            self.fields = Fields::default();
            return;
        }
        let of = ask.arr("fields");
        if self.fields.seen.len() != of.len() {
            self.fields.seen = vec![false; of.len()];
        }
        self.fields.of = of.to_vec();
        if self.chosen.iter().all(Vec::is_empty) && self.own.iter().all(Own::blank) && !self.fields.touched {
            for (n, field) in of.iter().enumerate() {
                let Some(stands) = field.get("value").map(|value| stands(field, value)) else { continue };
                let words: Vec<String> = stands.iter().filter_map(J::as_str).map(str::to_owned).collect();
                if choices(field).is_empty() {
                    if let Some(own) = self.own.get_mut(n) {
                        *own = Own { on: true, words: Editor::answer(words.concat()) };
                    }
                } else if let Some(chosen) = self.chosen.get_mut(n) {
                    *chosen = words;
                }
            }
            // It comes with the card, which was not drawn yet.
            let came = self.came;
            self.turn_to(self.question, ask.arr("questions"));
            self.came = came;
        }
        self.sees();
    }

    /// The field on the card is in sight from here on.
    fn sees(&mut self) {
        if let Some(seen) = self.fields.seen.get_mut(self.question) {
            *seen = true;
        }
    }

    /// Another field came to the card: what was said over the one before is of
    /// no use beside it.
    pub(super) fn comes_to_field(&mut self) {
        if self.is_form() {
            (self.said, self.fields.declines) = (None, None);
            self.sees();
        }
    }

    /// Whether it is a form of a server's.
    pub(super) fn is_form(&self) -> bool {
        !self.fields.of.is_empty()
    }

    /// Something was chosen or written in it.
    pub(super) fn fills(&mut self) {
        if self.is_form() {
            (self.fields.touched, self.fields.declines) = (true, None);
            self.said = None;
        }
    }

    fn field(&self, n: usize) -> Option<(&J, &[String], &str)> {
        let words = self.own.get(n).map_or("", |own| own.words.field.value.as_str());
        Some((self.fields.of.get(n)?, self.chosen.get(n).map_or(&[], Vec::as_slice), words))
    }

    /// Whether field `n` was in sight and has what fits it, or may stay
    /// empty; none where it is no form.
    pub(super) fn field_done(&self, n: usize) -> Option<bool> {
        let (field, chosen, words) = self.field(n)?;
        Some(self.fields.seen.get(n) == Some(&true) && value(field, chosen, words).is_ok())
    }

    /// Whether what stands in field `n` does not fit it, as the row of all of
    /// them says: of one that is being written once no more mends it.
    pub(super) fn field_wrong(&self, n: usize) -> bool {
        self.field(n).is_some_and(|(field, chosen, words)| value(field, chosen, words).is_err_and(|why| why != NEEDED) && (n != self.question || self.fields.tried == Some(n) || never(field, chosen, words)))
    }

    /// Whether the field shown is a line, which Return always leaves.
    pub(super) fn field_is_a_line(&self) -> bool {
        self.fields.of.get(self.question).is_some_and(|field| matches!(kind(field), "number" | "whole" | "email" | "address" | "date" | "time"))
    }

    /// Whether what is chosen in the field shown can be let go of again.
    pub(super) fn field_may_be_empty(&self) -> bool {
        self.fields.of.get(self.question).is_some_and(|field| !field.flag("needed"))
    }

    /// What stands over the buttons for the field shown: what it takes, or,
    /// with `true`, why what is there is not that.
    pub(super) fn field_line(&self) -> Option<(String, bool)> {
        let (field, chosen, words) = self.field(self.question)?;
        let wrong = value(field, chosen, words).err().filter(|_| self.fields.tried == Some(self.question) || never(field, chosen, words));
        wrong.map(|why| (why, true)).or_else(|| Some((takes(field)?, false)))
    }

    /// Its person tried to go on from a field that does not fit yet.
    pub(super) fn tries_field(&mut self) {
        self.fields.tried = Some(self.question);
    }

    /// What the empty field under the card says.
    pub(super) fn field_hint(&self) -> Option<&'static str> {
        let field = self.fields.of.get(self.question)?;
        Some(if field.flag("needed") { "Write it here" } else { "Write it here, or leave it empty" })
    }

    /// All that was filled in, by the ids of the fields.
    fn form(&self) -> J {
        let mut form = J::obj();
        for n in 0..self.fields.of.len() {
            let Some((field, chosen, words)) = self.field(n) else { continue };
            if let (Some(id), Ok(Some(value))) = (field.str("id"), value(field, chosen, words)) {
                form.set(id, value);
            }
        }
        form
    }

    /// The words of its fields that are texts, which are worth keeping where
    /// the form goes before they were sent.
    pub(super) fn field_texts(&self) -> Vec<&str> {
        let texts = self.fields.of.iter().zip(&self.own).filter(|(field, own)| kind(field) == "text" && field.str("value").map(str::trim) != Some(own.words.field.value.trim()));
        texts.map(|(_, own)| own.words.field.value.trim()).filter(|words| !words.is_empty()).collect()
    }
}

impl Talk {
    /// Sends what was filled in to the server that asked for it.
    pub(super) fn send_form(&mut self, ask: &J) {
        let Some(a) = &mut self.asking else { return };
        let form = a.form();
        if let Err(why) = form::content(ask, &form) {
            a.said = Some(why);
            return;
        }
        (a.said, a.told, a.unheard) = (None, true, false);
        let request = J::obj().with("do", "answer").with("ask", a.ask.as_str()).with("form", form);
        self.answer_sent = Some(Instant::now());
        self.ask(request);
        self.has_answered();
    }

    /// Declines the form: over what was filled in only with a second press,
    /// which is not that of a double click.
    pub(super) fn decline_form(&mut self) {
        let live = self.asking.as_ref().is_some_and(|a| self.is_live(&a.ask));
        let Some(a) = self.asking.as_mut().filter(|a| live && a.is_form()) else { return };
        let pressed = a.fields.declines;
        if a.fields.touched && pressed.is_none_or(|at| at.elapsed() < TWICE) {
            a.fields.declines = pressed.or_else(|| Some(Instant::now()));
            a.said = Some(ONCE_MORE.to_owned());
            return;
        }
        (a.said, a.told, a.unheard) = (None, true, false);
        let request = J::obj().with("do", "answer").with("ask", a.ask.as_str()).with("choice", DECLINES);
        self.answer_sent = Some(Instant::now());
        self.ask(request);
    }

    /// The answer to a form was not taken, as `why` says: the field that this
    /// names comes to the card, with the rest of it.
    pub(super) fn field_refused(&mut self, ask: &J, why: &str) {
        let of = |field: &J| field.str("name").and_then(|name| why.strip_prefix(name)?.strip_prefix(": ")).map(str::to_owned);
        let Some((n, why)) = ask.arr("fields").iter().enumerate().find_map(|(n, field)| Some((n, of(field)?))) else { return };
        self.go_to_question(n);
        if let Some(a) = self.asking.as_mut().filter(|a| a.question == n && a.said.is_some() || a.question == n && !a.told) {
            a.said = Some(why);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(of: &str) -> J {
        J::parse(&format!(r#"{{"id":"x","name":"X",{of}}}"#)).unwrap()
    }

    fn says(of: &str, words: &str) -> String {
        match value(&field(of), &[], words) {
            Ok(value) => value.map_or("empty".to_owned(), |value| value.text()),
            Err(why) => why,
        }
    }

    /// A number is taken as it is written anywhere, and one that two people
    /// read as two numbers is not.
    #[test]
    fn a_number_that_can_be_read_in_two_ways_is_not_taken() {
        let of = |words: &str| says(r#""type":"number""#, words);
        for (words, number) in [("2,5", "2.5"), ("2.5", "2.5"), (" -3 ", "-3"), ("+4", "4"), ("0,125", "0.125"), ("1234,567", "1234.567"), ("1000", "1000"), ("1,25", "1.25"), (".5", "0.5"), ("1e3", "1000")] {
            assert_eq!(of(words), number, "{words}");
        }
        for words in ["1,500", "1.500", "+1,500"] {
            assert_eq!(of(words), "This can be read as 1500 or as 1.5. Write one of them.", "{words}");
        }
        assert_eq!(of("-12,500"), "This can be read as -12500 or as -12.5. Write one of them.");
        for (words, plain) in [("1,500,000", "1500000"), ("1.500,25", "1500.25"), ("1 500", "1500"), ("12’500.5", "12500.5")] {
            assert_eq!(of(words), format!("Write it as {plain}."), "{words}");
        }
        assert_eq!(says(r#""type":"whole""#, "1,500"), "Write it as 1500.");
        assert_eq!(says(r#""type":"whole""#, "2,5"), "Only a whole number fits here.");
        for words in ["three", "1,50,000", "inf", "NaN", "12 apples", "1..2", "-"] {
            assert_eq!(of(words), "This is no number.", "{words}");
        }
        assert_eq!([says(r#""type":"whole","min":1,"max":9"#, "12"), says(r#""type":"whole","min":1,"max":9"#, "0"), says(r#""type":"number""#, ""), says(r#""type":"number","needed":true"#, " ")], ["At most 9.", "At least 1.", "empty", "This is needed."]);
    }

    /// Days and times are told as they were written, in this computer's zone
    /// where they name none, with the hour that zone had on that day.
    #[test]
    fn a_day_and_a_time_are_told_in_one_way() {
        struct Summer;
        impl Zone for Summer {
            fn offset(&self, at: i64) -> i64 {
                if (1_806_022_800..1_824_771_600).contains(&at) { 7200 } else { 3600 }
            }
        }
        for (words, told) in [("2027-01-04", "2027-01-04"), ("2027/1/4", "2027-01-04"), ("4.1.2027", "2027-01-04"), ("2028-02-29", "2028-02-29")] {
            assert_eq!(day(words).as_deref(), Ok(told));
        }
        assert_eq!(day("4/1/2027").unwrap_err(), "Write the year first, such as 2027-01-04.");
        for words in ["2027-13-04", "2027-02-29", "soon", "2027-01", "27-01-04"] {
            assert_eq!(day(words).unwrap_err(), "This is no date.", "{words}");
        }
        let of = |words: &str| moment(words, &Summer);
        for (words, told) in [("2027-01-04 9:30", "2027-01-04T09:30:00+01:00"), ("2027-07-04 09:30", "2027-07-04T09:30:00+02:00"), ("2027-07-04T09:30:15Z", "2027-07-04T09:30:15Z"), ("4.7.2027 09:30 -03:30", "2027-07-04T09:30:00-03:30")] {
            assert_eq!(of(words).as_deref(), Ok(told));
        }
        assert_eq!(of("2027-01-04").unwrap_err(), "Write the time after the day, such as 2027-01-04 09:30.");
        for words in ["2027-01-04 24:30", "2027-01-04 9", "tomorrow at nine", "2027-01-04 09:30:75"] {
            assert_eq!(of(words).unwrap_err(), "This is no day with a time.", "{words}");
        }
        assert_eq!([as_here(&moment("2027-07-04 09:30", &Local).unwrap()), as_here("2027-07-04T09:30:15+13:45")], ["2027-07-04 09:30", "2027-07-04T09:30:15+13:45"]);
    }

    /// While something is written it is said to be wrong only where nothing
    /// more would mend it; what it takes stands there until then.
    #[test]
    fn a_field_says_what_it_takes_until_no_more_letters_mend_it() {
        let all = r#"[{"id":"n","name":"How many","type":"whole","min":1,"max":9,"needed":true},{"id":"d","name":"When","type":"date"},{"id":"t","name":"Words","type":"text","most":5},{"id":"m","name":"Which","type":"many","most":1,"choices":[{"id":"a","name":"A"},{"id":"b","name":"B"}]}]"#;
        let ask = J::parse(&format!(r#"{{"asks":"form","fields":{all}}}"#)).unwrap();
        let mut a = Asking { chosen: vec![vec![]; 4], own: (0..4).map(|_| Own::default()).collect(), ..Asking::default() };
        a.takes_form(&ask);
        let mut line = |n: usize, words: &str, chosen: &[&str]| {
            (a.question, a.own[n], a.chosen[n]) = (n, Own { on: true, words: Editor::answer(words.to_owned()) }, chosen.iter().map(|id| (*id).to_owned()).collect());
            a.sees();
            let (said, wrong) = a.field_line().unwrap_or_default();
            format!("{}{said}", if wrong { "! " } else { "" })
        };
        for (n, words, said) in [
            (0, "", "A whole number from 1 to 9."), (0, "-", "A whole number from 1 to 9."), (0, "0", "A whole number from 1 to 9."), (0, "12", "! At most 9."), (0, "x", "! This is no number."),
            (1, "2027-0", "A day, such as 2027-01-04."), (1, "soon", "A day, such as 2027-01-04."),
            (2, "five", "At most 5 letters."), (2, "five and more", "! At most 5 letters."),
        ] {
            assert_eq!(line(n, words, &[]), said, "{words}");
        }
        assert_eq!([line(3, "", &["a"]), line(3, "", &["a", "b"])], ["Choose at most 1.", "! Choose at most 1."]);
        // Once one tried to go on with it, it says why not.
        (a.question, a.own[1]) = (1, Own { on: true, words: Editor::answer("soon".to_owned()) });
        assert!(a.field_done(1) == Some(false) && !a.field_wrong(1));
        a.tries_field();
        assert_eq!(a.field_line(), Some(("This is no date.".to_owned(), true)));
        assert!(a.field_wrong(1));
    }

    /// What the server put in stands there from the start, but is no answer
    /// before it was seen; what may stay empty is not sent where it does.
    #[test]
    fn what_the_server_put_in_goes_once_it_was_seen_and_nothing_goes_that_is_empty() {
        let ask = J::parse(r#"{"asks":"form","fields":[{"id":"name","name":"Name","type":"text","value":"Orbit"},{"id":"on","name":"Shown","type":"yes","value":false},{"id":"tags","name":"Tags","type":"many","choices":[{"id":"a","name":"A"},{"id":"b","name":"B"}],"value":["b"]},{"id":"count","name":"Count","type":"whole","value":3},{"id":"of","name":"Of","type":"text"}]}"#).unwrap();
        let mut a = Asking { chosen: vec![vec![]; 5], own: (0..5).map(|_| Own::default()).collect(), ..Asking::default() };
        a.takes_form(&ask);
        assert_eq!((0..5).map(|n| a.field_done(n)).collect::<Vec<_>>(), [Some(true), Some(false), Some(false), Some(false), Some(false)]);
        for n in 1..5 {
            a.question = n;
            a.sees();
        }
        assert!((0..5).all(|n| a.field_done(n) == Some(true)));
        assert_eq!(a.form().text(), r#"{"name":"Orbit","on":false,"tags":["b"],"count":3}"#);
        assert!(a.field_texts().is_empty());
        a.own[4] = Own { on: true, words: Editor::answer(" the long way round ".to_owned()) };
        assert_eq!((a.field_texts(), a.form().str("of")), (vec!["the long way round"], Some("the long way round")));
        // Told again with its answer, its values stand by the names it has.
        let told = J::parse(&ask.text()).unwrap().with("answer", J::obj().with("form", a.form()));
        assert_eq!(answers(&told).unwrap().text(), r#"{"name":["Orbit"],"on":["no"],"tags":["b"],"count":["3"],"of":["the long way round"]}"#);
    }

    /// The form on a card as a window has it, whose `Waker` can be made by
    /// itself on Linux alone.
    #[cfg(target_os = "linux")]
    mod heard {
        use super::super::super::asking::Pick;
        use super::super::super::asking::tests::heard::{chat, hears, refused, tells};
        use super::*;
        use desktop::window::{Key, modifiers};

        const RETURN: u16 = 0x24;
        const TAB: u16 = 0x30;
        const ESCAPE: u16 = 0x35;

        const FORM: &str = r#""of":"form","title":"What should the release be *called*?","server":"notes","what":"Update Moonship on this device to fill it in here.","choices":[{"id":"decline","name":"Decline","no":true}],"fields":[{"id":"name","name":"Name","about":"As people read it","type":"text","needed":true,"most":20},{"id":"count","name":"How many","type":"whole","min":1,"max":9,"value":3},{"id":"loud","name":"Tell everybody","type":"yes","needed":true}]"#;

        fn asked(card: &str) -> Talk {
            let mut talk = chat();
            hears(&mut talk, &tells("a", card, "open"));
            let a = talk.asking.as_mut().unwrap();
            (a.drawn, a.came, a.since) = (true, None, None);
            talk
        }

        fn press(talk: &mut Talk, code: u16, held: usize) -> bool {
            talk.question_key(&Key { code, modifiers: held, ..Key::default() }, 1.)
        }

        fn types(talk: &mut Talk, words: &str) {
            assert!(talk.writing_own(), "the field has the keys");
            talk.field().select_all();
            let taken = if words.is_empty() { talk.field().field.value.clear(); true } else { talk.field().insert(words) };
            talk.own_written(taken);
        }

        /// The field shown, and what stands over the buttons.
        fn at(talk: &Talk) -> (usize, String) {
            let a = talk.asking.as_ref().unwrap();
            let line = a.said.clone().map(|said| (said, true)).or_else(|| a.field_line()).map(|(line, wrong)| format!("{}{line}", if wrong { "! " } else { "" }));
            (a.question, line.unwrap_or_default())
        }

        fn sent(talk: &Talk) -> Vec<String> {
            talk.asked.iter().filter(|(_, request)| request.str("do") == Some("answer")).map(|(_, request)| request.get("form").map(J::text).or(request.str("choice").map(str::to_owned)).unwrap_or_default()).collect()
        }

        /// A form goes field by field with the keys alone: one that is needed
        /// waits and says so, what its server put in goes only once it was
        /// seen, and all of it goes once, with a press of its own.
        #[test]
        fn a_form_is_filled_in_with_the_keys_and_goes_once() {
            let mut talk = asked(FORM);
            let ask = talk.open_ask().unwrap();
            assert_eq!((ask.str("of"), ask.str("what"), ask.j.arr("questions").len()), ("choose", "", 3));
            assert_eq!(ask.j.arr("questions")[0].str("title"), Some("What should the release be \\*called\\*\\?\n\n**Name** · needed\n\nAs people read it"));
            assert_eq!((at(&talk), &*talk.own_hint()), ((0, "At most 20 letters.".to_owned()), "Write it here"));
            // Return on it empty: it waits, and says why.
            press(&mut talk, RETURN, 0);
            assert_eq!(at(&talk), (0, "! This is needed.".to_owned()));
            talk.over_question();
            types(&mut talk, "Orbit 2");
            assert_eq!(at(&talk).1, "At most 20 letters.");
            press(&mut talk, RETURN, 0);
            // The next has the keys at once, and what stands in it.
            assert_eq!((at(&talk), &*talk.own_hint()), ((1, "A whole number from 1 to 9.".to_owned()), "Write it here, or leave it empty"));
            assert_eq!(talk.field().field.value, "3");
            types(&mut talk, "12");
            assert_eq!(at(&talk).1, "! At most 9.");
            press(&mut talk, RETURN, 0);
            assert_eq!(at(&talk).0, 1);
            types(&mut talk, "4");
            press(&mut talk, TAB, 0);
            assert_eq!(at(&talk), (2, String::new()));
            // To the ones before, and no way round the ends.
            for to in [1, 0, 0] {
                press(&mut talk, TAB, modifiers::SHIFT);
                assert_eq!(at(&talk).0, to);
            }
            press(&mut talk, TAB, 0);
            press(&mut talk, TAB, 0);
            press(&mut talk, TAB, 0);
            assert_eq!(at(&talk).0, 2);
            // The first Return lights the first of its choices, the second
            // takes it: nothing goes by itself.
            press(&mut talk, RETURN, 0);
            press(&mut talk, RETURN, 0);
            assert!(!talk.steps_on() && sent(&talk).is_empty());
            press(&mut talk, RETURN, 0);
            assert_eq!(sent(&talk), [r#"{"name":"Orbit 2","count":4,"loud":true}"#]);
            press(&mut talk, RETURN, 0);
            talk.card_press(&Pick::Decline);
            assert_eq!(sent(&talk).len(), 1);
        }

        /// What was not seen is not sent: the button leads to it first.
        #[test]
        fn what_a_server_put_in_is_seen_before_it_goes() {
            let mut talk = asked(&FORM.replace(r#""needed":true,"most":20"#, r#""value":"Orbit""#).replace(r#""type":"yes","needed":true"#, r#""type":"yes","value":false"#));
            for to in [1, 2] {
                talk.answer_question();
                assert_eq!((at(&talk).0, sent(&talk).len()), (to, 0));
            }
            talk.answer_question();
            assert_eq!(sent(&talk), [r#"{"name":"Orbit","count":3,"loud":false}"#]);
            // One may leave what is not needed empty, and take a choice back.
            let mut talk = asked(&FORM.replace(r#""needed":true,"most":20"#, r#""value":"Orbit""#).replace(r#""type":"yes","needed":true"#, r#""type":"yes","value":false"#));
            talk.over_question();
            types(&mut talk, "");
            talk.answer_question();
            types(&mut talk, " ");
            talk.answer_question();
            talk.option(1, false);
            talk.answer_question();
            assert_eq!(sent(&talk), ["{}"]);
        }

        /// A form with something filled in is declined by a second press, not
        /// by the second of a double click; one that nobody touched at once.
        #[test]
        fn a_form_is_declined_over_what_was_filled_in_with_a_second_press() {
            let mut talk = asked(FORM);
            talk.card_press(&Pick::Decline);
            assert_eq!(sent(&talk), ["decline"]);
            let mut talk = asked(FORM);
            talk.over_question();
            types(&mut talk, "Orbit 2");
            for _ in 0..2 {
                talk.card_press(&Pick::Decline);
                assert_eq!((at(&talk).1, sent(&talk).len()), (format!("! {ONCE_MORE}"), 0));
            }
            // Written on, it asks once more.
            types(&mut talk, "Orbit 3");
            assert_eq!(at(&talk).1, "At most 20 letters.");
            talk.card_press(&Pick::Decline);
            let pressed = &mut talk.asking.as_mut().unwrap().fields.declines;
            *pressed = pressed.and_then(|at| at.checked_sub(TWICE));
            talk.card_press(&Pick::Decline);
            assert_eq!(sent(&talk), ["decline"]);
        }

        /// Esc folds a form with what was written in it, and opens it at the
        /// same place; in words of a question's own it is another matter.
        #[test]
        fn a_form_is_folded_and_opened_as_it_was() {
            let mut talk = asked(FORM);
            talk.over_question();
            types(&mut talk, "Orbit 2");
            press(&mut talk, ESCAPE, 0);
            assert!(talk.folded() && !talk.writing_own());
            talk.fold_question(false);
            assert!(talk.writing_own() && talk.field().field.value == "Orbit 2");
        }

        /// What its server does not take is said at the field it is about, with
        /// all that was filled in still there.
        #[test]
        fn a_refused_form_says_it_at_its_field() {
            let mut talk = asked(&FORM.replace(r#""type":"yes","needed":true"#, r#""type":"yes","value":false"#));
            talk.over_question();
            types(&mut talk, "Orbit 2");
            for _ in 0..3 {
                talk.answer_question();
            }
            let key = talk.asked.last().unwrap().0.clone();
            hears(&mut talk, &[refused(&key, "How many: At most 2.")]);
            assert_eq!(at(&talk), (1, "! At most 2.".to_owned()));
            types(&mut talk, "2");
            assert_eq!(at(&talk).1, "A whole number from 1 to 9.");
            talk.answer_question();
            assert_eq!(sent(&talk), [r#"{"name":"Orbit 2","count":2,"loud":false}"#]);
        }

        /// The words of a form that went unanswered are in the field; what
        /// only it had a use for is not.
        #[test]
        fn the_words_of_a_form_that_went_are_in_the_field() {
            let mut talk = asked(FORM);
            talk.over_question();
            types(&mut talk, "Orbit 2");
            talk.answer_question();
            types(&mut talk, "7");
            hears(&mut talk, &tells("a", FORM, "gone"));
            talk.follow_ask();
            talk.lingering.as_mut().unwrap().1 = Instant::now();
            talk.follow_ask();
            assert_eq!(talk.composer.text(), "Orbit 2");
        }
    }
}
