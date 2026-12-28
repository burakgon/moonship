//! What a server that an agent works with asks of the person (0.51; MCP calls
//! it elicitation): a yes or a no, a form of a few fields, or a page of the
//! server's own to open, as to sign in there. Whatever the agent, it comes to
//! every client as one card. What a client answers is looked over here, for
//! the agents hand it on as it is: the server gets what it asked for, or is
//! told no. Only a person answers, and never for the next time as well.

use super::js::J;

/// What the card is of.
pub const FORM: &str = "form";
pub const LINK: &str = "link";

/// The most fields of a form, choices of one, and letters of what a server
/// says at a place. A form with more than that is not one for a person.
const FIELDS: usize = 60;
const CHOICES: usize = 500;
const LETTERS: usize = 4000;
/// The longest address of a page.
const ADDRESS: usize = 8 << 10;

/// Whether `card` is one of these.
pub fn is(card: &J) -> bool {
    matches!(card.str("of"), Some(FORM | LINK))
}

/// Who asks, as the person knows it.
fn server(request: &J) -> &str {
    ["mcp_server_name", "serverName"].iter().find_map(|name| request.str(name)).map(str::trim).filter(|name| !name.is_empty()).unwrap_or("A server")
}

/// The card of what a server asks with `request`, laid on `item`, which has
/// its id. Agents hand the request on with the members MCP has, each in its
/// own spelling. None where a person could not see it whole: then the server
/// is told no, and the person that it was (`declined`).
pub fn card(item: J, request: &J) -> Option<J> {
    let choice = |id: &str, name: &str| J::obj().with("id", id).with("name", name);
    let decline = || choice("decline", "Decline").with("no", true);
    let words = request.str("message").map(str::trim).filter(|words| !words.is_empty());
    let title = words.map_or_else(|| format!("{} asks something.", server(request)), str::to_owned);
    if title.chars().count() > LETTERS {
        return None;
    }
    let item = item.with("kind", "ask").with("state", "open").with("title", title).with("server", server(request));
    if request.str("mode") == Some("url") {
        let url = request.str("url").filter(|url| opens(url))?;
        return Some(item.with("of", LINK).with("url", url).with("what", url).with("choices", J::Arr(vec![choice("done", "Done").with("main", true), decline()])));
    }
    let schema = ["requested_schema", "requestedSchema"].iter().find_map(|name| request.get(name)).cloned().unwrap_or_default();
    let fields = fields(&schema, request.arr("property_order"))?;
    // A client that knows no such card has these words and choices alone.
    let (choices, item) = if fields.is_empty() {
        (vec![choice("accept", "Accept").with("main", true), decline()], item)
    } else {
        (vec![decline()], item.with("what", "Update Moonship on this device to fill it in here."))
    };
    Some(item.with("of", FORM).with("fields", J::Arr(fields)).with("choices", J::Arr(choices)))
}

/// What the person reads where a server was told no without them.
pub fn declined(request: &J) -> String {
    match request.str("mode") {
        Some("url") => format!("{} asked to open a page that a chat does not open. It was declined.", server(request)),
        _ => format!("{} asked for a form that a chat cannot show. It was declined.", server(request)),
    }
}

/// Whether a page is one of the web: anything else would be opened by a
/// program of this computer, with what the server wrote.
fn opens(url: &str) -> bool {
    let begins = |scheme: &str| url.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)) && url.len() > scheme.len();
    url.len() <= ADDRESS && !url.contains(|c: char| c.is_whitespace() || c.is_control()) && (begins("https://") || begins("http://"))
}

/// The fields of `schema`, in the `order` the server wrote them in where the
/// agent tells that; none at all is a yes or a no. Nothing where one of them
/// cannot be shown, or one has to be given that the schema does not have.
fn fields(schema: &J, order: &[J]) -> Option<Vec<J>> {
    let given = schema.get("properties").map(J::members).unwrap_or_default();
    let needed: Vec<&str> = schema.arr("required").iter().filter_map(J::as_str).collect();
    if given.len() > FIELDS || needed.iter().any(|name| !given.iter().any(|(id, _)| id == name)) {
        return None;
    }
    let mut all = given.iter().map(|(id, asked)| field(id, asked, needed.contains(&id.as_str()))).collect::<Option<Vec<J>>>()?;
    all.sort_by_key(|field| order.iter().position(|id| id.as_str() == field.str("id")).unwrap_or(order.len()));
    Some(all)
}

/// One field: what it is called, what it takes, and what stands in it.
fn field(id: &str, asked: &J, needed: bool) -> Option<J> {
    let said = |part: &str| asked.str(part).map(str::trim).filter(|words| !words.is_empty());
    let mut from = choices(asked)?;
    let kind = match asked.str("type").unwrap_or(if from.is_empty() { "" } else { "string" }) {
        "string" if !from.is_empty() => "one",
        "string" => match asked.str("format") {
            Some("email") => "email",
            Some("uri") => "address",
            Some("date") => "date",
            Some("date-time") => "time",
            _ => "text",
        },
        "number" => "number",
        "integer" => "whole",
        "boolean" => "yes",
        "array" => {
            from = choices(asked.get("items")?)?;
            if from.is_empty() { return None } else { "many" }
        }
        // One within another, and what nobody knows yet.
        _ => return None,
    };
    if from.len() > CHOICES || [said("title"), said("description")].into_iter().flatten().any(|words| words.chars().count() > LETTERS) {
        return None;
    }
    let mut field = J::obj().with("id", id).with("name", said("title").unwrap_or(id)).with("type", kind);
    if let Some(about) = said("description") {
        field.set("about", about);
    }
    if needed {
        field.set("needed", true);
    }
    let bounds = match kind {
        "number" | "whole" => [("min", "minimum"), ("max", "maximum")],
        "text" => [("least", "minLength"), ("most", "maxLength")],
        "many" => [("least", "minItems"), ("most", "maxItems")],
        _ => [("", ""); 2],
    };
    for (bound, told) in bounds {
        if let Some(value) = asked.num(told) {
            field.set(bound, value);
        }
    }
    if !from.is_empty() {
        field.set("choices", J::Arr(from));
    }
    // What the server put in, where it would take that itself.
    if let Some(value) = asked.get("default").and_then(|value| fits(&field, value).ok()).filter(|value| value.as_str() != Some("")) {
        field.set("value", value);
    }
    Some(field)
}

/// What `of` lets one choose from, each by its value and its name: none where
/// it is no choice, and nothing where a value is no word.
fn choices(of: &J) -> Option<Vec<J>> {
    let names = of.arr("enumNames");
    let plain = of.arr("enum").iter().enumerate().map(|(at, value)| Some((value.as_str()?, names.get(at).and_then(J::as_str))));
    let titled = ["oneOf", "anyOf"].into_iter().flat_map(|how| of.arr(how)).map(|one| Some((one.str("const")?, one.str("title"))));
    let choice = |(id, name): (&str, Option<&str>)| J::obj().with("id", id).with("name", name.map(str::trim).filter(|name| !name.is_empty()).unwrap_or(id));
    plain.chain(titled).map(|one| one.map(choice)).collect()
}

/// What the server gets of `form`, the fields of `card` as a client sent
/// them: each as its schema wants it, one that was left empty not at all. Else
/// what does not fit, with the name of its field.
pub fn content(card: &J, form: &J) -> Result<J, String> {
    let fields = card.arr("fields");
    let J::Obj(given) = form else { return Err("Fill in the form, or decline.".into()) };
    if let Some((id, _)) = given.iter().find(|(id, _)| !fields.iter().any(|field| field.str("id") == Some(id))) {
        return Err(format!("The form has no field “{id}”."));
    }
    let mut content = J::obj();
    for field in fields {
        let (id, needed) = (field.str("id").unwrap_or_default(), field.flag("needed"));
        let value = form.get(id).filter(|value| !matches!(value, J::Null));
        // Words that may be none are none; anything else is not there then.
        let none = |value: &&J| value.as_str() == Some("") && !(needed && field.str("type") == Some("text")) || !needed && matches!(value, J::Arr(all) if all.is_empty());
        match value.filter(|value| !none(value)) {
            Some(value) => content.set(id, fits(field, value)?),
            None if needed => return Err(format!("{}: This is needed.", named(field))),
            None => {}
        }
    }
    Ok(content)
}

fn named(field: &J) -> &str {
    field.str("name").unwrap_or_default()
}

/// A number as one reads it: a whole one without its point.
fn shown(number: f64) -> String {
    J::from(number).text()
}

/// `value` for `field` as the server gets it, or why it is none for it.
fn fits(field: &J, value: &J) -> Result<J, String> {
    let name = named(field);
    let kind = field.str("type").unwrap_or_default();
    let (min, max) = (field.num("min"), field.num("max"));
    let (least, most) = (field.num("least"), field.num("most"));
    let offered = |id: &str| field.arr("choices").iter().any(|choice| choice.str("id") == Some(id));
    let words = value.as_str().unwrap_or_default();
    match kind {
        "number" | "whole" => {
            // One written by hand, "2,5" too.
            let number = value.as_num().or_else(|| words.trim().replace(',', ".").parse().ok()).filter(|number: &f64| number.is_finite());
            let number = number.ok_or_else(|| format!("{name}: This is no number."))?;
            if kind == "whole" && number.fract() != 0.0 {
                return Err(format!("{name}: Only a whole number fits here."));
            }
            if let Some(min) = min.filter(|min| number < *min) {
                return Err(format!("{name}: At least {}.", shown(min)));
            }
            if let Some(max) = max.filter(|max| number > *max) {
                return Err(format!("{name}: At most {}.", shown(max)));
            }
            return Ok(J::from(number));
        }
        "yes" => return if matches!(value, J::Bool(_)) { Ok(value.clone()) } else { Err(format!("{name}: Say yes or no.")) },
        "many" => {
            let J::Arr(all) = value else { return Err(format!("{name}: This is not one of its choices.")) };
            let mut taken: Vec<&str> = Vec::new();
            for one in all {
                let one = one.as_str().filter(|one| offered(one)).ok_or_else(|| format!("{name}: This is not one of its choices."))?;
                if !taken.contains(&one) {
                    taken.push(one);
                }
            }
            if let Some(least) = least.filter(|least| (taken.len() as f64) < *least) {
                return Err(format!("{name}: Choose at least {}.", shown(least)));
            }
            if let Some(most) = most.filter(|most| taken.len() as f64 > *most) {
                return Err(format!("{name}: Choose at most {}.", shown(most)));
            }
            return Ok(J::Arr(taken.into_iter().map(J::from).collect()));
        }
        _ => {}
    }
    let words = value.as_str().ok_or_else(|| format!("{name}: This is no text."))?;
    let letters = words.chars().count() as f64;
    let why = match kind {
        "one" if !offered(words) => format!("{name}: This is not one of its choices."),
        "email" if !email(words) => format!("{name}: This is no email address."),
        "address" if !address(words) => format!("{name}: This is no address."),
        "date" if !day(words) => format!("{name}: This is no date."),
        "time" if !moment(words) => format!("{name}: This is no date with a time and its zone."),
        "text" if least.is_some_and(|least| letters < least) => format!("{name}: At least {} letters.", shown(least.unwrap_or_default())),
        "text" if most.is_some_and(|most| letters > most) => format!("{name}: At most {} letters.", shown(most.unwrap_or_default())),
        _ => return Ok(value.clone()),
    };
    Err(why)
}

fn email(words: &str) -> bool {
    words.split_once('@').is_some_and(|(who, place)| !who.is_empty() && !place.is_empty() && !place.contains('@')) && !words.contains(char::is_whitespace)
}

/// Any address with its scheme, not only one of the web.
fn address(words: &str) -> bool {
    let scheme = |scheme: &str| scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    words.split_once(':').is_some_and(|(before, rest)| scheme(before) && !rest.is_empty()) && !words.contains(char::is_whitespace)
}

/// `2027-01-04`.
fn day(words: &str) -> bool {
    words.len() == 10 && crate::tasks::schedule::parse_date(words).is_some()
}

/// `2027-01-04T09:30:00+03:00`, of any year.
fn moment(words: &str) -> bool {
    let Some((date, time)) = words.split_once(['T', 't', ' ']) else { return false };
    day(date) && crate::usage::rfc3339(&format!("2000-01-01T{time}")).is_some()
}

/// What the server is told for the person's `answer` to a card.
pub fn reply(answer: &J) -> J {
    let says = |action: &str| J::obj().with("action", action);
    match (answer.get("form"), answer.str("choice")) {
        (Some(form), _) => says("accept").with("content", form.clone()),
        (None, Some("accept")) => says("accept").with("content", J::obj()),
        // The page was opened; what was done there the server hears itself.
        (None, Some("done")) => says("accept"),
        _ => says("decline"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asks(schema: &str) -> J {
        J::parse(&format!(r#"{{"mcp_server_name":"asker","mode":"form","message":"Who is it for?","requested_schema":{schema}}}"#)).unwrap()
    }

    fn of(schema: &str) -> J {
        card(J::obj().with("id", "ask-1"), &asks(schema)).unwrap_or_default()
    }

    /// The one field of a form, as it is told.
    fn one(schema: &str) -> String {
        of(&format!(r#"{{"type":"object","properties":{{"x":{schema}}}}}"#)).arr("fields").first().map(J::text).unwrap_or_default()
    }

    /// Each kind of field that MCP has, and what a client is told of it.
    #[test]
    fn each_field_a_server_asks_for_is_told_as_what_it_takes() {
        for (schema, told) in [
            (r#"{"type":"string"}"#, r#"{"id":"x","name":"x","type":"text"}"#),
            (r#"{"type":"string","title":" Name ","description":"How it is called","minLength":2,"maxLength":20,"default":"Ada"}"#, r#"{"id":"x","name":"Name","type":"text","about":"How it is called","least":2,"most":20,"value":"Ada"}"#),
            (r#"{"type":"string","format":"email"}"#, r#"{"id":"x","name":"x","type":"email"}"#),
            (r#"{"type":"string","format":"uri","default":"https://e.com/a"}"#, r#"{"id":"x","name":"x","type":"address","value":"https://e.com/a"}"#),
            (r#"{"type":"string","format":"date","default":"2027-01-04"}"#, r#"{"id":"x","name":"x","type":"date","value":"2027-01-04"}"#),
            (r#"{"type":"string","format":"date-time"}"#, r#"{"id":"x","name":"x","type":"time"}"#),
            // A format nobody knows is words.
            (r#"{"type":"string","format":"hostname"}"#, r#"{"id":"x","name":"x","type":"text"}"#),
            (r#"{"type":"integer","minimum":1,"maximum":9,"default":3}"#, r#"{"id":"x","name":"x","type":"whole","min":1,"max":9,"value":3}"#),
            (r#"{"type":"number","minimum":0.5,"default":0}"#, r#"{"id":"x","name":"x","type":"number","min":0.5}"#),
            (r#"{"type":"boolean","default":false}"#, r#"{"id":"x","name":"x","type":"yes","value":false}"#),
            (r#"{"type":"string","enum":["red","blue"],"enumNames":["Red"],"default":"blue"}"#, r#"{"id":"x","name":"x","type":"one","choices":[{"id":"red","name":"Red"},{"id":"blue","name":"blue"}],"value":"blue"}"#),
            (r#"{"type":"string","oneOf":[{"const":"s","title":"Small"},{"const":"l","title":"Large"}],"default":"huge"}"#, r#"{"id":"x","name":"x","type":"one","choices":[{"id":"s","name":"Small"},{"id":"l","name":"Large"}]}"#),
            (r#"{"enum":["only"]}"#, r#"{"id":"x","name":"x","type":"one","choices":[{"id":"only","name":"only"}]}"#),
            (r#"{"type":"array","items":{"type":"string","enum":["a","b"]},"minItems":1,"maxItems":2,"default":["b"]}"#, r#"{"id":"x","name":"x","type":"many","least":1,"most":2,"choices":[{"id":"a","name":"a"},{"id":"b","name":"b"}],"value":["b"]}"#),
            (r#"{"type":"array","items":{"anyOf":[{"const":"a","title":"First"}]}}"#, r#"{"id":"x","name":"x","type":"many","choices":[{"id":"a","name":"First"}]}"#),
            // What nothing here can show: another form in it, a list of
            // words, choices that are no words, a kind nobody knows.
            (r#"{"type":"object","properties":{"y":{"type":"string"}}}"#, ""),
            (r#"{"type":"array","items":{"type":"string"}}"#, ""),
            (r#"{"type":"string","enum":["a",2]}"#, ""),
            (r#"{"type":"colour"}"#, ""),
            ("{}", ""),
        ] {
            assert_eq!(one(schema), told, "{schema}");
        }
    }

    /// The four of them: a yes or a no, a form, one that is told no at once,
    /// and a page.
    #[test]
    fn a_server_asks_for_a_yes_a_form_or_a_page_and_what_cannot_be_shown_whole_is_told_no() {
        let plain = r#"{"id":"ask-1","kind":"ask","state":"open","title":"Who is it for?","server":"asker","of":"form","fields":[],"choices":[{"id":"accept","name":"Accept","main":true},{"id":"decline","name":"Decline","no":true}]}"#;
        for schema in [r#"{"type":"object","properties":{}}"#, "{}", "null"] {
            assert_eq!(of(schema).text(), plain, "{schema}");
        }
        // In the server's order where the agent tells it, for JavaScript puts
        // names that are numbers first.
        let mut asked = asks(r#"{"type":"object","properties":{"2":{"type":"string"},"name":{"type":"string"},"count":{"type":"integer"}},"required":["name"]}"#);
        asked.set("property_order", J::parse(r#"["name","2","count"]"#).unwrap());
        let form = card(J::obj().with("id", "ask-1"), &asked).unwrap();
        let ids: Vec<(&str, bool)> = form.arr("fields").iter().map(|field| (field.str("id").unwrap(), field.flag("needed"))).collect();
        assert_eq!(ids, [("name", true), ("2", false), ("count", false)]);
        assert_eq!((form.arr("choices").len(), form.str("what").is_some()), (1, true));
        // One that has to be given and is no field, or more than a person
        // reads.
        assert_eq!(of(r#"{"type":"object","properties":{"a":{"type":"string"}},"required":["b"]}"#), J::Null);
        let many: Vec<String> = (0..=FIELDS).map(|n| format!(r#""f{n}":{{"type":"string"}}"#)).collect();
        assert_eq!(of(&format!(r#"{{"properties":{{{}}}}}"#, many.join(","))), J::Null);
        assert_eq!(declined(&asked), "asker asked for a form that a chat cannot show. It was declined.");

        let page = |url: &str| J::obj().with("serverName", "asker").with("mode", "url").with("message", "").with("url", url);
        let link = card(J::obj().with("id", "ask-2"), &page("HTTPS://e.com/in?a=b")).unwrap();
        assert_eq!((link.str("of"), link.str("url"), link.str("title")), (Some("link"), Some("HTTPS://e.com/in?a=b"), Some("asker asks something.")));
        assert_eq!(link.arr("choices").iter().filter_map(|choice| choice.str("id")).collect::<Vec<_>>(), ["done", "decline"]);
        for url in ["file:///etc/passwd", "javascript:alert(1)", "https://", "https://e.com/a b", "vscode://run", &format!("https://e.com/{}", "a".repeat(ADDRESS))] {
            assert!(card(J::obj(), &page(url)).is_none(), "{url}");
        }
        assert_eq!(declined(&page("file:///x")), "asker asked to open a page that a chat does not open. It was declined.");
    }

    #[test]
    fn what_a_person_filled_in_goes_as_the_server_wants_it_or_is_said_not_to_fit_by_its_fields_name() {
        let form = of(
            r#"{"type":"object","properties":{"name":{"type":"string","title":"Name","minLength":2,"maxLength":5},"note":{"type":"string"},"count":{"type":"integer","title":"How many","minimum":1,"maximum":9},"part":{"type":"number"},
            "color":{"type":"string","title":"Color","enum":["red","blue"]},"tags":{"type":"array","title":"Tags","items":{"enum":["a","b","c"]},"minItems":2,"maxItems":2},"fast":{"type":"boolean"},
            "mail":{"type":"string","title":"Mail","format":"email"},"page":{"type":"string","format":"uri"},"on":{"type":"string","format":"date"},"at":{"type":"string","format":"date-time"}},"required":["name","note"]}"#,
        );
        let given = |form_: &str| match content(&form, &J::parse(form_).unwrap()) {
            Ok(content) => content.text(),
            Err(why) => why,
        };
        let all = r#"{"name":"Çağ","note":"","count":2,"part":2.5,"color":"blue","tags":["a","b"],"fast":false,"mail":"ada@example.com","page":"mailto:ada","on":"1912-06-23","at":"1912-06-23T09:30:00.5+03:00"}"#;
        assert_eq!(given(all), all);
        // Left empty is not there, whatever stands for it; a number written
        // by hand is one.
        assert_eq!(given(r#"{"name":"Ada","note":"x","count":" 3 ","part":"2,5","color":"","tags":[],"mail":null}"#), r#"{"name":"Ada","note":"x","count":3,"part":2.5}"#);
        for (wrong, why) in [
            (r#"{"note":"x"}"#, "Name: This is needed."),
            (r#"{"name":"Ada"}"#, "note: This is needed."),
            (r#"{"name":"A","note":""}"#, "Name: At least 2 letters."),
            (r#"{"name":"Ada Lovelace","note":""}"#, "Name: At most 5 letters."),
            (r#"{"name":3,"note":""}"#, "Name: This is no text."),
            (r#"{"name":"Ada","note":"","count":0}"#, "How many: At least 1."),
            (r#"{"name":"Ada","note":"","count":10}"#, "How many: At most 9."),
            (r#"{"name":"Ada","note":"","count":1.5}"#, "How many: Only a whole number fits here."),
            (r#"{"name":"Ada","note":"","count":"many"}"#, "How many: This is no number."),
            (r#"{"name":"Ada","note":"","part":true}"#, "part: This is no number."),
            (r#"{"name":"Ada","note":"","color":"green"}"#, "Color: This is not one of its choices."),
            (r#"{"name":"Ada","note":"","tags":["a","z"]}"#, "Tags: This is not one of its choices."),
            (r#"{"name":"Ada","note":"","tags":["a","a"]}"#, "Tags: Choose at least 2."),
            (r#"{"name":"Ada","note":"","tags":["a","b","c"]}"#, "Tags: Choose at most 2."),
            (r#"{"name":"Ada","note":"","fast":"yes"}"#, "fast: Say yes or no."),
            (r#"{"name":"Ada","note":"","mail":"ada"}"#, "Mail: This is no email address."),
            (r#"{"name":"Ada","note":"","page":"e.com/a"}"#, "page: This is no address."),
            (r#"{"name":"Ada","note":"","on":"2027-02-29"}"#, "on: This is no date."),
            (r#"{"name":"Ada","note":"","at":"09:30"}"#, "at: This is no date with a time and its zone."),
            (r#"{"name":"Ada","note":"","at":"2027-01-04T09:30:00"}"#, "at: This is no date with a time and its zone."),
            (r#"{"name":"Ada","note":"","size":"l"}"#, "The form has no field “size”."),
            ("[]", "Fill in the form, or decline."),
        ] {
            assert_eq!(given(wrong), why, "{wrong}");
        }
    }

    #[test]
    fn the_server_hears_what_was_filled_in_or_a_no() {
        let answer = |answer: &str| reply(&J::parse(answer).unwrap()).text();
        assert_eq!(answer(r#"{"by":"Ada","form":{"name":"Ada"}}"#), r#"{"action":"accept","content":{"name":"Ada"}}"#);
        assert_eq!(answer(r#"{"by":"Ada","choice":"accept"}"#), r#"{"action":"accept","content":{}}"#);
        assert_eq!(answer(r#"{"by":"Ada","choice":"done"}"#), r#"{"action":"accept"}"#);
        assert_eq!(answer(r#"{"by":"Ada","choice":"decline"}"#), r#"{"action":"decline"}"#);
    }
}
