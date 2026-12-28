//! The diagrams and formulas of `samples.md`, drawn as they were when they
//! were looked at last: `samples.txt` says what was drawn then, shape by
//! shape and word by word, in a dark theme and in a light one. After a
//! change that is meant, look at them all again as the window paints them
//! (`app::talk::drawing::tests::pictures_of_the_samples` in the product),
//! then have it written anew: `LOOKED_AT=1 cargo test --test samples`.
use moonship_draw::{answer, STACK};
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

const SAMPLES: &str = include_str!("samples.md");
const DRAWN: &str = include_str!("samples.txt");

/// What is said of a text, on the stack a drawing has.
fn ask(what: &str, text: &str, dark: bool) -> Value {
    let (paper, ink, accent) = if dark { ("0b0b0c", "e8e8ed", "4f7dff") } else { ("f3f3f4", "1d1d1f", "2f62f0") };
    let asked = json!({ "id": 1, "what": what, "text": text, "dark": dark, "paper": paper, "ink": ink, "accent": accent, "now": 1_798_000_000_000_i64 }).to_string();
    let said = std::thread::Builder::new().stack_size(STACK).spawn(move || answer(&asked)).unwrap().join().unwrap();
    serde_json::from_str(&said).unwrap()
}

/// The samples: the name of each, what it is and its text.
fn samples() -> Vec<(String, &'static str, String)> {
    SAMPLES.split("\n## ").skip(1).map(|part| {
        let (name, rest) = part.split_once('\n').unwrap();
        let (_, rest) = rest.split_once("```").unwrap();
        let (kind, rest) = rest.split_once('\n').unwrap();
        let (text, _) = rest.split_once("\n```").unwrap();
        (name.to_owned(), if kind == "mermaid" { "diagram" } else { "block" }, text.to_owned())
    }).collect()
}

/// The box around the points of "M1 2L3 4C1 2 3 4 5 6Z", and how many steps
/// it has.
fn around(steps: &str) -> ([f64; 4], usize) {
    let numbers: Vec<f64> = steps.split(|c: char| c == ' ' || c.is_ascii_uppercase()).filter(|word| !word.is_empty()).map(|word| word.parse().unwrap()).collect();
    let (mut least, mut most) = ([f64::MAX; 2], [f64::MIN; 2]);
    for (n, v) in numbers.iter().enumerate() {
        least[n % 2] = least[n % 2].min(*v);
        most[n % 2] = most[n % 2].max(*v);
    }
    ([least[0], least[1], most[0] - least[0], most[1] - least[1]], steps.chars().filter(char::is_ascii_uppercase).count())
}

/// A picture in words, one line for each part of it: its numbers whole, its
/// colors in a dark theme and in a light one.
fn told(dark: &Value, light: &Value) -> String {
    let mut out = String::new();
    if let Some(why) = dark["no"].as_str() {
        assert_eq!(dark, light);
        return format!("no {why} {} {}\n", dark["line"], dark["said"].as_str().unwrap_or_default()).replace(" null", "").replace(" \n", "\n");
    }
    let number = |j: &Value, name: &str| j[name].as_f64().unwrap_or(0.0).round() + 0.0;
    let _ = writeln!(out, "{} {} {} {}", dark["kind"].as_str().unwrap(), number(dark, "w"), number(dark, "h"), number(dark, "base"));
    let (one, two) = (dark["items"].as_array().unwrap(), light["items"].as_array().unwrap());
    assert_eq!(one.len(), two.len());
    for (item, other) in one.iter().zip(two) {
        let color = |name: &str| match (item[name].as_str(), other[name].as_str()) {
            (Some(a), Some(b)) => format!(" #{a} #{b}"),
            _ => " none".into(),
        };
        if let Some(steps) = item["d"].as_str() {
            assert_eq!(item["d"], other["d"]);
            let ([x, y, w, h], count) = around(steps);
            let _ = write!(out, "shape {} {} {} {} of {count}{}{}", x.round() + 0.0, y.round() + 0.0, w.round(), h.round(), color("f"), color("s"));
            let dash = if item["dash"].is_array() { " dashed" } else { "" };
            let holes = item["holes"].as_array().into_iter().flatten().map(|hole| format!(" but {}", [0, 1, 2, 3].map(|n| hole[n].as_f64().unwrap().round().to_string()).join(" ")));
            let _ = writeln!(out, "{dash}{}", holes.collect::<String>());
        } else {
            let style: String = [("b", " bold"), ("i", " italic"), ("turn", " turned")].iter().filter(|(name, _)| !item[name].is_null()).map(|(_, word)| *word).collect();
            let _ = writeln!(out, "word {} {} {} at {}{}{style} {}", number(item, "x"), number(item, "y"), number(item, "z"), item["a"], color("f"), item["t"]);
        }
    }
    out
}

/// Whether two lines say the same, their numbers a point apart at most: a
/// library of the system's may reckon the last digit of a curve otherwise.
fn same(was: &str, now: &str) -> bool {
    let (was, now): (Vec<&str>, Vec<&str>) = (was.split(' ').collect(), now.split(' ').collect());
    was.len() == now.len() && was.iter().zip(&now).all(|(a, b)| a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(a), Ok(b)) if (a - b).abs() <= 1.0))
}

#[test]
fn the_samples_are_drawn_as_they_were_when_they_were_looked_at() {
    let samples = samples();
    let mut all = String::new();
    for (name, what, text) in &samples {
        let _ = write!(all, "== {name}\n{}", told(&ask(what, text, true), &ask(what, text, false)));
    }
    if std::env::var_os("LOOKED_AT").is_some() {
        return std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples.txt"), all).unwrap();
    }
    let parts = |all: &str| -> Vec<Vec<String>> { all.split("== ").skip(1).map(|part| part.lines().map(str::to_owned).collect()).collect() };
    let (was, now) = (parts(DRAWN), parts(&all));
    assert_eq!(was.iter().map(|part| &part[0]).collect::<Vec<_>>(), now.iter().map(|part| &part[0]).collect::<Vec<_>>(), "other samples");
    let other: Vec<String> = was.iter().zip(&now).filter_map(|(was, now)| {
        let at = was.iter().zip(now).position(|(was, now)| !same(was, now)).or_else(|| (was.len() != now.len()).then(|| was.len().min(now.len())))?;
        let line = |part: &Vec<String>| part.get(at).cloned().unwrap_or("nothing".into());
        Some(format!("{}, line {at}: {}, and it was {}", was[0], line(now), line(was)))
    }).collect();
    assert!(other.is_empty(), "drawn otherwise:\n{}", other.join("\n"));
    let drawn = |what: &str| samples.iter().zip(&now).filter(|((_, kind, _), part)| kind == &what && !part[1].starts_with("no ")).count();
    assert!(drawn("diagram") >= 40 && drawn("block") >= 30, "{} {}", drawn("diagram"), drawn("block"));
}

/// Words are drawn as they are meant, wherever they stand: a break is one,
/// other HTML is left out, and no letter of a name is lost.
#[test]
fn the_words_of_a_label_are_drawn_as_they_are_meant() {
    let places = [
        ("flowchart", "flowchart LR\n  A[\"@\"] --> B"),
        ("line", "flowchart LR\n  A -->|\"@\"| B"),
        ("subgraph", "flowchart LR\n  subgraph S[\"@\"]\n    A --> B\n  end"),
        ("sequence", "sequenceDiagram\n  participant A as @\n  A->>B: ok"),
        ("message", "sequenceDiagram\n  A->>B: @"),
        ("class", "classDiagram\n  class A[\"@\"]"),
        ("relation", "classDiagram\n  A --> B : @"),
        ("state", "stateDiagram-v2\n  state \"@\" as X\n  [*] --> X"),
        ("entity", "erDiagram\n  A[\"@\"] {\n    string id\n  }"),
        ("task", "gantt\n  dateFormat YYYY-MM-DD\n  @ :a1, 2026-01-01, 5d"),
        ("slice", "pie\n  \"@\" : 40\n  \"Rest\" : 60"),
        ("tag", "gitGraph\n  commit tag: \"@\""),
        ("idea", "mindmap\n  root((Root))\n    [\"@\"]"),
        ("event", "timeline\n  Monday : @"),
        ("stage", "journey\n  section One\n    @: 5: Ada"),
        ("corner", "quadrantChart\n  quadrant-1 \"@\"\n  A: [0.3, 0.6]"),
        ("point", "quadrantChart\n  \"@\": [0.3, 0.6]"),
        ("axis", "xychart-beta\n  x-axis \"@\" [a, b]\n  bar [1, 2]"),
        ("bar", "xychart-beta\n  x-axis [\"@\", b]\n  bar [1, 2]"),
        ("requirement", "requirementDiagram\n  requirement one {\n    id: 1\n    text: \"@\"\n    risk: low\n    verifymethod: test\n  }"),
        ("person", "C4Context\n  Person(a, \"@\")"),
        ("use", "C4Context\n  Person(a, \"A\")\n  System(b, \"B\")\n  Rel(a, b, \"@\")"),
        ("flow", "sankey-beta\n\n\"@\",Rest,10"),
        ("block", "block-beta\n  a[\"@\"]"),
        ("bits", "packet-beta\n  0-31: \"@\""),
        ("card", "kanban\n  Todo\n    a[\"@\"]"),
        ("service", "architecture-beta\n  service a(server)[\"@\"]"),
        ("curve", "radar-beta\n  axis a, b, c\n  curve x[\"@\"]{1, 2, 3}"),
        ("leaf", "treemap-beta\n  \"@\": 10\n  \"Rest\": 12"),
    ];
    let labels = [
        ("a && b", "a && b"),
        ("one<br>two<br/>three", "one two three"),
        ("<strong>Bold</strong> and <i>slant</i>", "Bold and slant"),
        ("a < b and c > d", "a < b and c > d"),
        ("50% done", "50% done"),
        ("say #quot;hi#quot;", "say \"hi\""),
        ("snake_case_name", "snake_case_name"),
        ("🚀 go ✅", "🚀 go ✅"),
        ("İşi çöz ğı", "İşi çöz ğı"),
        ("你好世界", "你好世界"),
        ("costs $5 or $$6", "costs $5 or $$6"),
    ];
    // Not in Mermaid either: a name of an entity has no "%", what a tag says
    // stands as it is, and so does what a flow is between, of ASCII alone.
    let not_there = [("entity", "50% done"), ("tag", "<strong>Bold</strong> and <i>slant</i>"), ("flow", "one<br>two<br/>three"), ("flow", "<strong>Bold</strong> and <i>slant</i>"), ("flow", "say #quot;hi#quot;"), ("flow", "🚀 go ✅"), ("flow", "İşi çöz ğı"), ("flow", "你好世界")];
    let mut lost = vec![];
    for (place, source) in places {
        for (written, meant) in labels.into_iter().filter(|(written, _)| !not_there.contains(&(place, *written))) {
            let said = ask("diagram", &source.replace('@', written), true);
            let words: String = said["items"].as_array().into_iter().flatten().filter_map(|item| item["t"].as_str()).collect();
            let bare = |text: &str| text.replace(' ', "");
            if !bare(&words).contains(&bare(meant)) {
                lost.push(format!("{place}: {written:?} is {words:?} {}", said["no"]));
            }
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// Every dash takes a client as long as a line of its own: one finer than
/// anyone sees leaves the line whole, and very many are too much.
#[test]
fn a_line_has_no_more_dashes_than_can_be_seen_and_painted() {
    let links = |dash: &str, far: usize, many: usize| {
        let ends = |name: &str| (0..many).map(|n| format!("{name}{n}")).collect::<Vec<_>>().join(" & ");
        format!("%%{{init: {{\"flowchart\": {{\"rankSpacing\": {far}}}}}}}%%\nflowchart LR\n{} --> {}\nlinkStyle default stroke-dasharray:{dash}", ends("a"), ends("b"))
    };
    let dashes = |text: &str| -> Vec<String> {
        let said = ask("diagram", text, true);
        assert!(said["no"].is_null(), "{text}: {}", said["no"]);
        said["items"].as_array().unwrap().iter().filter(|item| item["dash"].is_array()).map(|item| item["dash"].to_string()).collect()
    };
    assert_eq!(dashes(&links("6 3", 50, 3)), ["[6,3]"; 9]);
    for fine in ["0.01 0.01", "0.004 0.004", "0.01 5", "5 0.01"] {
        assert_eq!(dashes(&links(fine, 5_000, 12)), [""; 0], "{fine}");
    }
    assert_eq!(dashes("gantt\ndateFormat YYYY-MM-DD\ntodayMarker stroke-dasharray:0.01 0.01\nA :2026-12-01, 60d"), [""; 0]);
    // Some twenty thousand of them, twice as many, and two million.
    assert_eq!(dashes(&links("1 1", 5_000, 3)).len(), 9);
    for (dash, far, many) in [("1 1", 10_000, 3), ("0.5 0.5", 15_000, 12)] {
        assert_eq!(ask("diagram", &links(dash, far, many), true)["no"], "large", "{dash} over {far}");
    }
}

/// An answer has room for hundreds of short texts, each kept as long as the
/// answer is: none asks for more than its letters may, by macros or by links
/// of all to all.
#[test]
fn a_short_text_asks_for_no_more_than_its_letters_may() {
    let rows = |letter: &str, rows: usize| {
        let (ten, hundred) = (letter.repeat(10), r"\a".repeat(10));
        format!(r"\def\a{{\text{{{ten}}}}}\def\b{{{hundred}\\}}\begin{{matrix}}{}\end{{matrix}}", r"\b".repeat(rows))
    };
    for letter in ["x", "漢"] {
        assert!(ask("block", &rows(letter, 1), true)["no"].is_null(), "{letter}");
        assert_eq!(ask("block", &rows(letter, 10), true)["no"], "large", "{letter}");
    }
    // What is written out is drawn, whatever letters it is of.
    for letter in ('!'..='~').filter(|c| !"\\{}$%#&_^~'".contains(*c)).chain("ΣΩ∮ℝ".chars()) {
        let said = ask("line", &letter.to_string().repeat(200), true);
        assert!(said["no"].is_null(), "{letter}: {}", said["no"]);
    }
    let all = |name: &str| (0..20).map(|n| format!("{name}{n}")).collect::<Vec<_>>().join(" & ");
    assert!(ask("diagram", &format!("flowchart LR\n{} --> {}", all("a"), all("b")), true)["no"].is_null());
}

/// Nothing hangs, ends the program or asks for more than there is: what is
/// too much is said to be.
#[test]
fn what_is_too_much_is_given_up() {
    let many = |n: usize, one: &dyn Fn(usize) -> String| (0..n).map(one).collect::<String>();
    let deep = |n: usize, open: &str, middle: &str, close: &str| open.repeat(n) + middle + &close.repeat(n);
    let texts = [
        ("diagram", "a chain", "flowchart LR\n".to_owned() + &many(4_000, &|n| format!("n{n}-->n{}\n", n + 1))),
        ("diagram", "all to all", format!("flowchart TD\n{}a --> {}b", many(60, &|n| format!("a{n} & ")), many(60, &|n| format!("b{n} & ")))),
        ("diagram", "groups in groups", "flowchart TD\n".to_owned() + &deep(1_500, "subgraph s\n", "A-->B\n", "end\n")),
        ("diagram", "settings in settings", format!("%%{{init: {}}}%%\nflowchart LR\nA-->B", deep(5_000, "{\"a\":", "1", "}"))),
        ("diagram", "one long word", format!("flowchart LR\nA[\"{}\"]", "x".repeat(60_000))),
        ("diagram", "states in states", "stateDiagram-v2\n".to_owned() + &deep(1_500, "state s {\n", "a-->b\n", "}\n")),
        ("diagram", "messages", "sequenceDiagram\n".to_owned() + &"A->>B: hello\n".repeat(3_000)),
        ("diagram", "a tick a minute", "gantt\ndateFormat YYYY-MM-DD\ntickInterval 1minute\nA :2000-01-01, 9999d".to_owned()),
        ("block", "roots of roots", deep(1_300, "\\sqrt{", "x", "}")),
        ("block", "a name for itself", "\\def\\a{\\a}\\a".to_owned()),
        ("block", "ten times ten times", format!("\\def\\a{{xxxxxxxxxx}}{}\\m", many(12, &|n| format!("\\def\\{}{{{}}}", (b'b' + n as u8) as char, format!("\\{}", (b'a' + n as u8) as char).repeat(10))))),
        ("block", "a rule across the room", "\\rule{1000000em}{1000000em}".to_owned()),
    ];
    for (what, name, text) in texts {
        let began = Instant::now();
        let said = ask(what, &text, true);
        assert!(began.elapsed() < Duration::from_secs(20), "{name} took {:?}", began.elapsed());
        assert!(said["no"] != "broken", "{name}: {said}");
        let size = said.to_string().len();
        assert!(size <= 8 << 20, "{name}: {size} bytes");
    }
    // Past the longest that is read at all.
    assert_eq!(ask("diagram", &("flowchart LR\n".to_owned() + &"a-->b\n".repeat(11_000)), true)["no"], "large");
    assert_eq!(ask("line", &"x+".repeat(5_000), true)["no"], "large");
}
