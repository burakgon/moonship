//! The page as it is laid out and pressed, of a computer that told what the
//! fixtures say.
use super::computer::Trial;
use super::*;
use crate::app::settings_screen::Section;

const EVERY: &str = include_str!("../../../tests/data/mcp/every-state.json");
const FIRST: &str = include_str!("../../../tests/data/mcp/first.json");
const FIRST_FOUND: &str = include_str!("../../../tests/data/mcp/first-found.json");
const UNREADABLE: &str = include_str!("../../../tests/data/mcp/unreadable.json");

/// Why Codex does not get a server that a project of a person has as well.
const KEPT: &str = "The project web has a “github” of its own, which Codex would mix with this one";

fn page_of(computers: &[(&str, &str, &str)]) -> McpPage {
    let computers = computers.iter().map(|(name, title, told)| Computer::trial(name, title, Told::parse(told).expect("a list"))).collect();
    McpPage { computers, ..McpPage::default() }
}

fn every_state() -> McpPage {
    page_of(&[("local", "This Mac", EVERY)])
}

fn show(page: &mut McpPage, pick: Pick) {
    let computer = &mut page.computers[0];
    computer.open_as(match &pick {
        Pick::Server(name) => Some(name),
        Pick::Found(..) => None,
    });
    computer.chosen = Some(pick);
}

fn server(name: &str) -> Pick {
    Pick::Server(name.into())
}

/// What the page says, in one text.
fn said(laid: &Laid) -> String {
    laid.parts
        .iter()
        .map(|(part, ..)| match part {
            Part::Words(words, ..) | Part::Middle(words, ..) | Part::Button(_, words, ..) | Part::Small(_, words, _) => words.clone(),
            Part::Row { name, line, .. } => format!("{name} | {line}"),
            Part::Draft { name, says, .. } => format!("{name} | {says}"),
            Part::Name { server, line } => format!("{server} | {line}"),
            Part::Cell { sentence, .. } => sentence.clone(),
            _ => String::new(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const SIZES: [(f64, f64); 6] = [(1600., 1000.), (1200., 800.), (1100., 760.), (700., 600.), (640., 600.), (480., 600.)];

/// Every size of a window at every scale, each with what it is called.
fn sizes(mut each: impl FnMut((usize, usize), f64, Place, &str)) {
    for scale in [1., 1.25, 2.] {
        for (width, height) in SIZES {
            let size = ((width * scale) as usize, (height * scale) as usize);
            each(size, scale, Place::of(Section::Mcp, size, scale), &format!("{width}×{height}@{scale}"));
        }
    }
}

fn over(one: &Rect, other: &Rect) -> bool {
    one.x < other.x + other.width && other.x < one.x + one.width && one.y < other.y + other.height && other.y < one.y + one.height
}

/// Nothing lies over another thing, nothing leaves its column, and no word
/// is cut but a name, a command, an address and what a tool does.
fn stands_right(laid: &Laid, called: &str) {
    let inner = |part: &Part| matches!(part, Part::Eye(..) | Part::Saved | Part::Tick(..) | Part::Small(Spot::Take(..), ..));
    for (n, (part, r, zone)) in laid.parts.iter().enumerate() {
        let column = match zone {
            Zone::Fixed => laid.sheet,
            Zone::List => laid.rows_view,
            Zone::Detail => laid.detail_view,
        };
        assert!(r.width > 0 && r.height > 0, "{called}: {part:?} has no room: {r:?}");
        assert!(r.x >= column.x && r.x + r.width <= column.x + column.width, "{called}: {part:?} {r:?} leaves {column:?}");
        for (other, o, of) in &laid.parts[n + 1..] {
            if of != zone || inner(part) != inner(other) {
                continue;
            }
            assert!(!over(r, o), "{called}: {part:?} {r:?} over {other:?} {o:?}");
        }
        let fits = |style: Style, words: &str, room: i32| wide(style, words, laid.scale) <= room;
        match part {
            Part::Button(_, words, ..) | Part::Small(_, words, _) => assert!(fits(Style::Tab, words, r.width - (8. * laid.scale) as i32), "{called}: the button “{words}” is cut in {r:?}"),
            Part::Middle(words, style, _) => assert!(fits(*style, words, r.width), "{called}: “{words}” is cut in {r:?}"),
            // What is cut is told whole by its tip.
            Part::Words(words, style, _) if laid.tips.iter().all(|(tip, ..)| !over(tip, r)) => assert!(fits(*style, words, r.width), "{called}: “{words}” is cut in {r:?}"),
            Part::Row { name, line, room, .. } => {
                assert!(fits(Style::Message, line, *room), "{called}: “{line}” is cut under {name}");
                assert!(fits(Style::Quiet, name, *room) || laid.tips.iter().any(|(tip, ..)| tip == r), "{called}: “{name}” is cut and no tip says it");
            }
            Part::Name { server, line } => {
                let room = r.width - ((TILE + 11.) * laid.scale).round() as i32;
                assert!(fits(Style::Quiet, server, room) && fits(Style::Message, line, room) || laid.tips.iter().any(|(tip, ..)| tip == r), "{called}: “{server}” is cut and no tip says it");
            }
            // The computer's name may be cut: the tip has the whole sentence.
            Part::Cell { says, sentence, .. } => {
                assert!(fits(Style::Message, says, r.width - (39. * laid.scale) as i32), "{called}: “{says}” is cut in {r:?}");
                assert!(laid.tips.iter().any(|(tip, _, words)| tip == r && words.starts_with(sentence.as_str())), "{called}: no tip says “{sentence}”");
            }
            Part::Draft { name, named, says, said, .. } => {
                assert!(fits(Style::Message, says, said.width), "{called}: “{says}” is cut for {name}");
                assert!(fits(Style::Entry, name, named.width) || laid.tips.iter().any(|(tip, ..)| tip == r), "{called}: “{name}” is cut and no tip says it");
                assert!(named.x >= r.x && said.x + said.width <= r.x + r.width, "{called}: {named:?} and {said:?} leave {r:?}");
            }
            // One line of an address or a key says something in it.
            Part::Field(field) => assert!(f64::from(r.width) >= laid.scale * if matches!(field, Field::ValueName(_)) { 100. } else { 150. }, "{called}: {field:?} has only {r:?}"),
            _ => {}
        }
    }
}

#[test]
fn every_state_stands_right_at_every_width_and_scale() {
    let mut page = every_state();
    let told = page.computers[0].told.clone().expect("told");
    let picks: Vec<Pick> = told.servers.iter().map(|server| Pick::Server(server.name.clone())).chain(told.found.iter().map(|found| Pick::Found(found.of[0].0.clone(), found.name.clone()))).collect();
    for pick in picks {
        show(&mut page, pick.clone());
        sizes(|size, scale, place, called| {
            page.inside = Some(place);
            stands_right(&page.lay_out(size, scale), &format!("{pick:?} {called}"));
        });
    }
}

#[test]
fn what_goes_on_stands_right_too() {
    let mut page = every_state();
    let long = Duration::from_secs(12);
    for (server_name, trial) in [("new", Trial::Trying(Duration::ZERO)), ("github", Trial::Trying(long)), ("linear", Trial::Asking("claude")), ("linear", Trial::Waiting("claude", Duration::ZERO)), ("linear", Trial::Waiting("claude", long)), ("linear", Trial::Ended("claude", "The sign-in was not finished.")), ("github", Trial::Refused("codex", "Its list could not be changed: another program changes it at the moment, try it again in a while.")), ("github", Trial::Sent(Job::Use { server: "github".into(), agent: "codex".into(), on: true })), ("github", Trial::Sent(Job::Remove("github".into())))] {
        show(&mut page, server(server_name));
        page.computers[0].goes_on(server_name, &trial);
        sizes(|size, scale, place, called| {
            page.inside = Some(place);
            stands_right(&page.lay_out(size, scale), &format!("{trial:?} {called}"));
        });
        page = every_state();
    }
}

/// What a row of the variables asks and says stands under it, and in its
/// column.
#[test]
fn what_is_asked_of_a_variable_stands_right_too() {
    for (called, asks, env) in [("asks", Some(0), None), ("none", None, Some(0)), ("some", None, Some(3)), ("many", None, Some(20))] {
        let mut page = every_state();
        show(&mut page, server("search"));
        page.asks = asks;
        page.env = env.map(|n| Copied::Found((0..n).map(|at| (format!("A_LONG_VARIABLE_{at}"), String::from("1"))).collect(), 0));
        sizes(|size, scale, place, at| {
            page.inside = Some(place);
            let laid = page.lay_out(size, scale);
            stands_right(&laid, &format!("{called} {at}"));
            assert_eq!(laid.rect(&Spot::CrossKeep(0)).is_some(), asks.is_some(), "{called} {at}");
            assert_eq!(laid.rect(&Spot::PasteCancel).is_some(), env.is_some(), "{called} {at}");
        });
    }
}

/// The longest name of a server, whose agents and tools are many.
#[test]
fn long_names_stand_right_too() {
    let long = EVERY.replace("\"search\"", &format!("\"{}\"", "a-search-".repeat(5))).replace("\"Claude Code\"", "\"Claude Code of the company\"");
    let mut page = page_of(&[("local", "This Mac", &long), ("one", "the-build-computer-in-the-cellar", EVERY), ("two", "studio", EVERY), ("three", "a-very-long-name-of-a-computer.example.com", EVERY)]);
    show(&mut page, server(&"a-search-".repeat(5)));
    sizes(|size, scale, place, called| {
        page.inside = Some(place);
        let laid = page.lay_out(size, scale);
        stands_right(&laid, called);
        let (whole, each) = laid.tabs.clone().expect("the tabs");
        assert_eq!(each.len(), 5, "All Computers, and each of them");
        assert!(whole.x + whole.width <= laid.sheet.x + laid.sheet.width && each.iter().all(|tab| tab.x + tab.width <= whole.x + whole.width), "{called}: {whole:?} {each:?} in {:?}", laid.sheet);
    });
}

/// A column that is scrolled further than it is long, as when the window
/// grew or a row went, ends where it is seen.
#[test]
fn a_column_never_stands_scrolled_past_its_end() {
    let mut page = every_state();
    show(&mut page, server("search"));
    let (size, scale) = ((1200, 800), 1.);
    page.inside = Some(Place::of(Section::Mcp, size, scale));
    let laid = page.lay_out(size, scale);
    let (list, detail) = (laid.rows_most, laid.detail_most);
    assert!(list > 0 && detail > 0);
    (page.list_top, page.detail_top) = (list, detail);
    let end = page.lay_out(size, scale);
    let bottom = |laid: &Laid, zone: Zone| laid.parts.iter().filter(|(.., of)| *of == zone).map(|(_, r, _)| r.y + r.height).max();
    (page.list_top, page.detail_top) = (list + 400, detail + 4000);
    let beyond = page.lay_out(size, scale);
    for zone in [Zone::List, Zone::Detail] {
        assert_eq!(bottom(&beyond, zone), bottom(&end, zone));
        assert!(bottom(&end, zone).unwrap() <= end.view(zone).y + end.view(zone).height);
    }
    // The wheel goes on from there, not from where it would have been.
    let tips = |laid: &Laid| laid.tips.iter().map(|(r, ..)| r.y).collect::<Vec<_>>();
    assert_eq!(tips(&beyond), tips(&end));
}

#[test]
fn the_first_states_and_what_does_not_read_stand_right() {
    for (name, told, words) in [("first", FIRST, "No MCP servers yet"), ("found", FIRST_FOUND, "No MCP servers in your list yet"), ("unreadable", UNREADABLE, "Try Again")] {
        let mut page = page_of(&[("local", "This Mac", told), ("orbit", "orbit", EVERY)]);
        sizes(|size, scale, place, called| {
            page.inside = Some(place);
            let laid = page.lay_out(size, scale);
            stands_right(&laid, &format!("{name} {called}"));
            assert!(said(&laid).replace('\n', " ").contains(words), "{name} {called}: {}", said(&laid));
        });
    }
}

/// A server that went from the list and not from an agent's own is in neither
/// column: that is said over both, and where nothing else is left.
#[test]
fn an_agent_that_keeps_a_server_that_went_is_told_of_over_the_list() {
    let keeps = "github is out of your list, but still in ~/.codex/config.toml: this Mac does not let Codex change it.";
    for list in [EVERY, FIRST, FIRST_FOUND] {
        let list = list.replacen('{', &format!(r#"{{"note": "{keeps}","#), 1);
        let mut page = page_of(&[("local", "This Mac", &list), ("studio", "studio", &list)]);
        for (tab, words) in [(0, keeps.to_owned()), (1, keeps.replace("this Mac", "studio"))] {
            page.tab = tab;
            sizes(|size, scale, place, called| {
                page.inside = Some(place);
                let laid = page.lay_out(size, scale);
                stands_right(&laid, called);
                // Over both columns, and nothing of it in them.
                let lines: Vec<(&str, Rect)> = laid.parts.iter().filter_map(|(part, r, _)| if let Part::Words(line, ..) = part { Some((line.as_str(), *r)).filter(|(_, r)| r.y < laid.body.y) } else { None }).collect();
                assert_eq!(lines.iter().map(|(line, _)| *line).collect::<Vec<_>>().join(" "), words, "{called}");
                let end = lines.iter().map(|(_, r)| r.y + r.height).max().unwrap();
                assert!(end <= laid.body.y && laid.list.is_none_or(|list| list.y == laid.body.y) && laid.detail_view.y >= laid.body.y, "{called}: {lines:?} over {:?}", laid.body);
            });
        }
    }
}

#[test]
fn a_form_stands_right_with_one_server_and_with_several() {
    for text in ["", "nothing that reads", "https://mcp.linear.app/mcp", "claude mcp add github -e GITHUB_TOKEN=<your token> -e GITHUB_API_URL_OF_THE_COMPANY=https://api.example.com -- npx -y @modelcontextprotocol/server-github", r#"{"mcpServers":{"one":{"command":"npx","args":["-y","one-server"],"env":{"KEY":"YOUR_KEY"}},"a-name-that-is-as-long-as-a-name-can-be-in-a-list":{"url":"https://two.example/mcp"},"three":{"type":"sse","url":"https://three.example/sse"},"linear":{"url":"https://mcp.linear.app/mcp"}}}"#] {
        let mut page = every_state();
        let mut form = Form::new();
        form.paste.insert(text);
        form.read(true);
        for open in [None, Some(0)] {
            form.open = open;
            page.computers[0].form = Some(form);
            sizes(|size, scale, place, called| {
                page.inside = Some(place);
                let laid = page.lay_out(size, scale);
                stands_right(&laid, &format!("the form with {text:?} {called}"));
                assert!(laid.rect(&Spot::Cancel).is_some(), "{called}");
            });
            form = page.computers[0].form.take().expect("the form");
        }
    }
}

#[test]
fn a_row_says_who_has_a_server_and_what_there_is_to_do() {
    let mut page = every_state();
    show(&mut page, server("github"));
    page.inside = Some(Place::of(Section::Mcp, (1200, 800), 1.));
    let says = said(&page.lay_out((1200, 800), 1.));
    for line in ["github | Claude Code, Codex and 3 more", "postgres | Claude Code and Codex", "linear | Needs you to sign in", "figma | Failed", "new | No agent", "browser | In Claude Code and Cursor"] {
        assert!(says.contains(line), "{line} is not in\n{says}");
    }
    // By name.
    let servers: Vec<&str> = page.computers[0].told.as_ref().expect("told").servers.iter().map(|server| server.name.as_str()).collect();
    assert!(servers.is_sorted_by_key(|name| name.to_lowercase()), "{servers:?}");
}

/// It cannot be tried or changed here: why is said, and what there is to do.
#[test]
fn of_an_entry_that_does_not_read_the_page_says_why_and_offers_to_remove_it() {
    const WHY: &str = "It does not read in ~/.config/moonship/mcp-servers: it has no name. Mend it there, or remove it here.";
    let mut page = every_state();
    let github = page.computers[0].told.as_mut().unwrap().servers.iter_mut().find(|server| server.name == "github").unwrap();
    (github.unread, github.revision, github.answered, github.why) = (true, 0, Some(mcp_list::Answered::Failed), WHY.into());
    github.tools.clear();
    github.used.iter_mut().for_each(|used| (used.on, used.fixed, used.why) = (false, true, "Does not get it, as it does not read".into()));
    show(&mut page, server("github"));
    sizes(|size, scale, place, which| {
        page.inside = Some(place);
        let laid = page.lay_out(size, scale);
        let says = said(&laid);
        assert!(says.contains("Does not read") && says.replace('\n', " ").contains("it has no name"), "{which}: {says}");
        assert!(laid.rect(&Spot::Remove).is_some() && laid.rect(&Spot::Try).is_none(), "{which}: {says}");
    });
}

/// “Every agent” is each of them: one that cannot be given the server is
/// left out by name.
#[test]
fn every_agent_is_said_where_each_of_them_has_it() {
    let mut page = every_state();
    page.inside = Some(Place::of(Section::Mcp, (1200, 800), 1.));
    let mut says = |change: fn(&mut told::Used)| {
        let told = page.computers[0].told.as_mut().unwrap();
        told.agents.truncate(3);
        let github = told.servers.iter_mut().find(|server| server.name == "github").unwrap();
        github.used.iter_mut().filter(|used| used.agent == "codex").for_each(change);
        said(&page.lay_out((1200, 800), 1.)).lines().find_map(|line| line.strip_prefix("github | ")).unwrap().to_owned()
    };
    assert_eq!(says(|_| {}), "Every agent");
    // Also where another of its profiles has it in a list of its own.
    assert_eq!(says(|used| (used.on, used.fixed, used.why) = (false, true, "Update Codex to give it this server".into())), "Claude Code and OpenCode");
    assert_eq!(says(|used| (used.fixed, used.why, used.theirs) = (false, String::new(), "GitHub".into())), "Every agent");
}

/// An agent whose own list could not be changed has what stands there,
/// whatever its switch says.
#[test]
fn a_row_names_no_agent_that_was_not_given_the_server() {
    let mut page = every_state();
    page.inside = Some(Place::of(Section::Mcp, (1200, 800), 1.));
    let told = page.computers[0].told.as_mut().unwrap();
    told.agents.truncate(2);
    let titles = told.agents.iter().map(|agent| agent.title.as_str()).collect::<Vec<_>>();
    assert_eq!(titles, ["Claude Code", "Codex"]);
    let mut says = |on: bool, written: bool| {
        let told = page.computers[0].told.as_mut().unwrap();
        let github = told.servers.iter_mut().find(|server| server.name == "github").unwrap();
        let codex = github.used.iter_mut().find(|used| used.agent == "codex").unwrap();
        (codex.on, codex.written, codex.why) = (on, written, "Its list could not be changed: Moonship may not write to it.".into());
        said(&page.lay_out((1200, 800), 1.)).lines().find_map(|line| line.strip_prefix("github | ")).unwrap().to_owned()
    };
    assert_eq!((says(true, false), says(false, true)), ("Claude Code".to_owned(), "Every agent".to_owned()));
}

/// The eye of a value is pressed, and its page is left before the computer has
/// answered: nothing stands open there when it is shown again.
#[test]
fn a_value_that_comes_late_for_its_eye_stays_dotted() {
    for (way, opens) in [("it is there still", true), ("another section", false), ("another server", false)] {
        let mut page = every_state();
        show(&mut page, server("search"));
        let answer = page.computers[0].asks_for("SEARCH_API_KEY");
        match way {
            "another section" => page.leave(&Waker::default()),
            "another server" => {
                page.computers[0].choose(Pick::Found("claude".into(), "browser".into()), &Waker::default());
                show(&mut page, server("search"));
            }
            _ => {}
        }
        let _ = answer.send(Ok(r#"{"version":1,"name":"SEARCH_API_KEY","value":"sk-made-up-0001"}"#.into()));
        page.poll(&Waker::default());
        let row = &page.fields().unwrap().rows[0];
        assert_eq!((row.open, row.value.text() == "sk-made-up-0001"), (opens, opens), "{way}");
    }
}

/// Add Variable, and then its value before its name.
#[test]
fn a_new_variables_value_may_be_written_before_its_name() {
    let (size, scale) = ((1200, 800), 1.);
    let mut page = every_state();
    page.inside = Some(Place::of(Section::Mcp, size, scale));
    show(&mut page, server("search"));
    let tab = |page: &mut McpPage, back: bool| {
        let laid = page.lay_out(size, scale);
        page.tab(&laid, back, &Waker::default());
    };
    let rows = |page: &McpPage| page.fields().unwrap().rows.len();
    let (name, value) = (Spot::Field(Field::ValueName(1)), Spot::Field(Field::Value(1)));
    page.add_value();
    assert_eq!((page.focus.clone(), rows(&page)), (Some(name.clone()), 2));
    tab(&mut page, false);
    assert_eq!((page.focus.clone(), rows(&page)), (Some(value.clone()), 2), "the row stays while the keys are in it");
    page.write("eu", false, &Waker::default());
    // On the way to its name nobody asks for that, and else its field does.
    tab(&mut page, true);
    assert_eq!((page.focus.clone(), page.fields().unwrap().refused(Field::ValueName(1))), (Some(name), None));
    tab(&mut page, false);
    assert_eq!((page.focus.clone(), page.fields().unwrap().rows[1].value.text()), (Some(value), "eu"));
    page.blur(&Waker::default());
    assert_eq!(page.fields().unwrap().refused(Field::ValueName(1)), Some("A variable needs a name, as API_KEY."));
    // One with nothing in it is none once the keys are out of it.
    let mut page = every_state();
    show(&mut page, server("search"));
    page.add_value();
    page.blur_to(Some(&Spot::AddValue), &Waker::default());
    assert_eq!(rows(&page), 1);
}

/// While a server is being added its form takes nothing more: that would go
/// with the form.
#[test]
fn a_form_on_its_way_takes_nothing_more() {
    let mut page = every_state();
    page.begin(&Waker::default());
    page.write("npx -y notes-server", true, &Waker::default());
    let field = |page: &mut McpPage, more: &str| {
        page.focus = Some(Spot::Field(Field::Name));
        page.write(more, false, &Waker::default());
        page.fields().unwrap().name.text().to_owned()
    };
    let before = field(&mut page, "my-");
    assert!(before.contains("my-") && before.contains("notes"), "{before}");
    page.computers[0].goes_on("", &Trial::Sent(Job::Add("[]".into())));
    assert_eq!(field(&mut page, "more"), before);
    page.focus = Some(Spot::Paste);
    page.write(" --more", false, &Waker::default());
    assert!(!page.computers[0].form.as_ref().unwrap().paste.field.value.contains("more"));
}

/// What a quit would take along: a server written in the form, there or put
/// away, and what stands typed over a server's own.
#[test]
fn what_is_kept_nowhere_is_known() {
    let mut page = every_state();
    show(&mut page, server("memory"));
    let unkept = |page: &McpPage| page.unkept(|_| true);
    assert_eq!(unkept(&page), Unkept::default());
    page.focus = Some(Spot::Field(Field::Name));
    page.field_mut().unwrap().select_all();
    page.write("github", false, &Waker::default());
    assert_eq!(unkept(&page), Unkept { servers: vec!["memory".into()], ..Unkept::default() });
    // Its name is taken: the page says so, and the quit is asked about.
    assert!(page.settle(Instant::now(), &Waker::default()).is_empty());
    assert_eq!((page.focus.clone(), unkept(&page).servers.len()), (Some(Spot::Field(Field::Name)), 1));
    assert!(page.fields().unwrap().refused(Field::Name).is_some_and(|why| why.contains("already")));
    page.begin(&Waker::default());
    assert!(!unkept(&page).form, "nothing is written in it yet");
    page.write("npx -y notes-server", true, &Waker::default());
    assert!(unkept(&page).form);
    page.leave(&Waker::default());
    assert_eq!(unkept(&page), Unkept { form: true, servers: vec!["memory".into()], going: false });
    // One of a computer that left the list is on no page any more.
    assert_eq!(page.unkept(|computer| computer != "local"), Unkept::default());
}

/// Add a Server pressed the moment the page is there, before the computer
/// told its list, is not lost.
#[test]
fn the_form_that_was_asked_for_too_early_comes_with_the_list() {
    let waker = &Waker::default();
    let mut page = page_of(&[("local", "This Mac", EVERY), ("studio", "studio", EVERY)]);
    let late: Vec<Option<Told>> = page.computers.iter_mut().map(|computer| computer.told.take()).collect();
    page.begin(waker);
    assert!(!page.forming());
    // Whoever went to another computer meanwhile gets none there.
    page.go_to_tab(1, waker);
    for (computer, told) in page.computers.iter_mut().zip(late) {
        computer.told = told;
    }
    page.show_wanted(waker);
    assert!(!page.forming());
    let told = page.computers[1].told.take();
    page.begin(waker);
    page.computers[1].told = told;
    page.show_wanted(waker);
    assert!(page.forming() && page.focus == Some(Spot::Paste));
}

/// The menu of a row has the words its page has on its buttons.
#[test]
fn a_rows_menu_says_what_the_buttons_of_its_page_say() {
    let mut page = every_state();
    let size = (1200, 800);
    page.inside = Some(Place::of(Section::Mcp, size, 1.));
    for (pick, words) in [(server("github"), &["Try Again", "Remove…"][..]), (server("new"), &["Try", "Remove…"]), (Pick::Found("claude".into(), "browser".into()), &["Add to the List"])] {
        show(&mut page, pick);
        assert_eq!(page.row_jobs(size, 1.).1.iter().map(|(words, ..)| *words).collect::<Vec<_>>(), words);
        let says = said(&page.lay_out(size, 1.));
        assert!(words.iter().all(|words| says.lines().any(|line| line == *words)), "{words:?} are not all in\n{says}");
    }
}

#[test]
fn an_agents_row_says_what_there_is_to_do_before_where_it_is() {
    let mut page = every_state();
    let says = |page: &mut McpPage, name: &str| {
        show(page, server(name));
        page.inside = Some(Place::of(Section::Mcp, (1600, 1400), 1.));
        said(&page.lay_out((1600, 1400), 1.))
    };
    let github = says(&mut page, "github");
    assert!(github.contains("In its own list, so also outside Moonship") && github.contains("Its arguments turn servers off"), "{github}");
    let linear = says(&mut page, "linear");
    for line in ["Not signed in", "Signed in", "Sign in there: /mcps in its Terminal", "Signs in for itself", "Sign In"] {
        assert!(linear.contains(line), "{line} is not in\n{linear}");
    }
    assert!(says(&mut page, "sentry").contains("Signed in on Personal, not on Work"));
    let memory = says(&mut page, "memory");
    assert!(memory.contains("Uses its own “Memory”") && memory.contains("Copy Command"), "{memory}");
    assert!(says(&mut page, "figma").contains("Update Codex to give it this server"));
    // What a switch cannot do has none.
    let laid = page.lay_out((1600, 1400), 1.);
    assert!(laid.rect(&Spot::Use("codex".into())).is_none() && laid.rect(&Spot::Use("claude".into())).is_some());
}

/// Why Codex does not get a server is said whole in up to two lines, and
/// else by what comes first, the whole in the tip.
#[test]
fn a_reason_that_is_long_for_its_line_is_said_shorter() {
    let mut page = every_state();
    show(&mut page, server("github"));
    let told = page.computers[0].told.as_mut().unwrap();
    let github = told.servers.iter_mut().find(|server| server.name == "github").unwrap();
    let codex = github.used.iter_mut().find(|used| used.agent == "codex").unwrap();
    (codex.on, codex.fixed, codex.why) = (false, true, KEPT.into());
    sizes(|size, scale, place, called| {
        page.inside = Some(place);
        let laid = page.lay_out(size, scale);
        stands_right(&laid, called);
        let says = said(&laid).replace('\n', " ");
        let whole = size.0 as f64 / scale >= 700.;
        assert!(says.contains("The project web has a “github” of its own"), "{called}: {says}");
        assert_eq!((says.contains(KEPT), laid.tips.iter().any(|(.., tip)| tip == KEPT)), (whole, !whole), "{called}: {says}");
    });
}

/// A switch that is off, of an agent that still has the server: its own list
/// could not be changed.
#[test]
fn an_agent_that_could_not_lose_a_server_says_so_beside_its_switch() {
    let mut page = every_state();
    show(&mut page, server("github"));
    let used = page.computers[0].told.as_mut().unwrap().servers.iter_mut().find(|server| server.name == "github").unwrap().used.iter_mut().find(|used| used.agent == "codex").unwrap();
    (used.on, used.written, used.why) = (false, true, "Its list could not be changed: Moonship may not write to it.".into());
    sizes(|size, scale, place, called| {
        page.inside = Some(place);
        let laid = page.lay_out(size, scale);
        stands_right(&laid, called);
        let says = said(&laid).replace('\n', " ");
        assert!(says.contains("Its list could not be changed: Moonship may not write to it.") && !says.contains("Copy Command"), "{called}: {says}");
        assert!(laid.parts.iter().any(|(part, ..)| matches!(part, Part::Switch(agent, false) if agent == "codex")), "{called}");
    });
}

/// A key in what a server runs has an eye in the end of its field, as that of
/// a variable has.
#[test]
fn the_eye_of_a_command_and_of_an_address_stands_right() {
    let mut page = every_state();
    for (name, field, shown) in [("postgres", Field::Command, "npx -y @modelcontextprotocol/server-postgres postgresql://reader:••••••••@db.example.com/orbit"), ("tracker", Field::Address, "https://tracker.example.com/mcp?key=••••••••")] {
        show(&mut page, server(name));
        let fields = &mut page.computers[0].open.as_mut().unwrap().fields;
        if field == Field::Command {
            fields.command.field.value = fields.command.field.value.replace("postgresql://localhost", "postgresql://reader:made-up@db.example.com");
        }
        sizes(|size, scale, place, called| {
            page.inside = Some(place);
            page.computers[0].goes_on(name, &Trial::Saved(What::Runs));
            let laid = page.lay_out(size, scale);
            stands_right(&laid, called);
            let at = |wants: &dyn Fn(&Part) -> bool| laid.parts.iter().find(|(part, ..)| wants(part)).map(|(_, r, _)| *r);
            let (eye, whole) = (at(&|part| matches!(part, Part::Eye(of, false) if *of == field)).unwrap(), at(&|part| matches!(part, Part::Field(of) if *of == field)).unwrap());
            assert!(eye.x > whole.x + whole.width - eye.width * 2 && eye.x + eye.width <= whole.x + whole.width, "{called}: {eye:?} is not in the end of {whole:?}");
            assert!(laid.parts.iter().any(|(part, ..)| *part == Part::Saved), "{called}");
            assert_eq!(page.rests_as(field).as_deref(), Some(shown));
        });
        page.fields_mut().unwrap().open = true;
        assert!(page.rests_as(field).is_some_and(|text| text.contains("made-up")));
    }
    // One without a key has none.
    show(&mut page, server("github"));
    assert_eq!(page.fields().unwrap().eye(Field::Command), None);
}

/// What there is to do about a failure stands after it.
#[test]
fn a_failure_says_what_to_do_next() {
    let mut page = page_of(&[("local", "This Mac", EVERY), ("orbit", "orbit", EVERY)]);
    let mut says = |name: &str| {
        show(&mut page, server(name));
        page.inside = Some(Place::of(Section::Mcp, (1200, 1400), 1.));
        said(&page.lay_out((1200, 1400), 1.)).replace('\n', " ")
    };
    let figma = says("figma");
    assert!(figma.contains("The variable FIGMA_TOKEN is not set. Set it in your shell's startup file, or write the token itself below."), "{figma}");
    let playwright = says("playwright");
    assert!(playwright.contains("npx is not on this Mac. It comes with Node.js: install that, then try again."), "{playwright}");
}

/// Under the agents: from when a change is there, and which of those that are
/// there have none of the list in a shell.
#[test]
fn from_when_a_change_is_there_is_said_of_the_agents_that_are_there() {
    const CHANGE: &str = "Chats have a change from your next message on.";
    let mut told = Told::parse(EVERY).expect("a list");
    assert_eq!(changes_say(&told), format!("{CHANGE} In a Terminal, Claude Code, OpenCode and Pi have it once Moonship starts them again. Typed in a shell, they have only their own servers."));
    told.agents.retain(|agent| !["claude", "opencode"].contains(&agent.id.as_str()));
    assert_eq!(changes_say(&told), format!("{CHANGE} In a Terminal, Pi has it once Moonship starts it again. Typed in a shell, it has only its own servers."));
    told.agents.retain(|agent| agent.id != "pi");
    assert_eq!(changes_say(&told), CHANGE);
}

#[test]
fn another_computers_words_name_that_computer() {
    let mut page = page_of(&[("orbit", "orbit", EVERY)]);
    show(&mut page, server("playwright"));
    page.inside = Some(Place::of(Section::Mcp, (1200, 1400), 1.));
    let says = said(&page.lay_out((1200, 1400), 1.));
    let says = says.replace('\n', " ");
    assert!(says.contains("npx is not on orbit. It comes with Node.js: install that on orbit, then try again.") && says.contains("Kept on orbit, in a file only you can read."), "{says}");
    assert_eq!(page.computers[0].sentence("This computer did not answer."), "orbit did not answer.");
    page.computers[0].told = None;
    assert!(said(&page.lay_out((1200, 1400), 1.)).contains("Reading the servers of orbit…"));
    page.computers[0].away = Some(page.computers[0].older());
    let says = said(&page.lay_out((1200, 1400), 1.)).replace('\n', " ");
    assert!(says.contains("Update Moonship on orbit to set up its MCP servers here.") && !says.contains("Try Again"), "{says}");
}

#[test]
fn the_question_names_every_file_and_what_stands_in_it() {
    let page = every_state();
    let asks = |agents: &[&str], servers: &[&str]| Asks { computer: "local".into(), agents: agents.iter().map(|id| (*id).to_owned()).collect(), servers: servers.iter().map(|name| (*name).to_owned()).collect() };
    let one = page.question(&asks(&["codex", "agy"], &["linear"])).expect("a question");
    assert_eq!(one.title, "Add linear to Codex's and Antigravity's own lists?");
    assert_eq!(one.block, ["~/.codex/config.toml", "~/.gemini/config/mcp_config.json"]);
    assert_eq!(one.after.iter().map(|(_, line)| line.as_str()).collect::<Vec<_>>(), ["Turn a server off or remove it, and its entry goes."]);
    let keyed = page.question(&asks(&["codex", "agy"], &["tracker", "github"])).expect("a question");
    assert_eq!(keyed.title, "Add 2 servers to Codex's and Antigravity's own lists?");
    assert_eq!(keyed.after.len(), 3, "headers and a key are said: {:?}", keyed.after);
    assert_eq!(page.question(&asks(&["agy"], &["github"])).expect("a question").title, "Add github to Antigravity's own list?");
    assert!(page.question(&asks(&["agy"], &["nowhere"])).is_none());
}

#[test]
fn an_agent_keeps_its_own_and_the_question_says_so() {
    let mut page = every_state();
    let own = |page: &mut McpPage, agent: &str, servers: &[&str]| {
        for server in page.computers[0].told.as_mut().unwrap().servers.iter_mut().filter(|server| servers.contains(&server.name.as_str())) {
            let used = server.used.iter_mut().find(|used| used.agent == agent).unwrap();
            (used.on, used.theirs) = (false, server.name.clone());
        }
    };
    let asks = Asks { computer: "local".into(), agents: vec!["codex".into(), "agy".into()], servers: ["github", "linear", "tracker"].map(str::to_owned).to_vec() };
    let says = |question: &Question| question.after.iter().map(|(_, line)| line.clone()).collect::<Vec<_>>();
    // The key in its address stands in Codex's list already, as Codex has it.
    own(&mut page, "codex", &["linear", "tracker"]);
    let question = page.question(&asks).expect("a question");
    assert_eq!(question.title, "Add 3 servers to Codex's and Antigravity's own lists?");
    assert_eq!(says(&question), ["Codex keeps its own linear and tracker.", "Antigravity's file holds the headers as they are. Only you can read it.", "Turn a server off or remove it, and its entry goes."]);
    own(&mut page, "agy", &["tracker"]);
    let question = page.question(&asks).expect("a question");
    assert_eq!(question.title, "Add 2 servers to Codex's and Antigravity's own lists?");
    assert_eq!(says(&question), ["Codex keeps its own linear and tracker.", "Antigravity keeps its own tracker.", "Turn a server off or remove it, and its entry goes."]);
    own(&mut page, "agy", &["github", "linear"]);
    own(&mut page, "codex", &["github"]);
    assert!(page.question(&asks).is_none(), "both have all of them");
}

/// While nothing is in the list yet, all of what the agents have can be added
/// whatever is looked at: large beside the list, or over it.
#[test]
fn all_can_be_added_while_one_of_them_is_looked_at() {
    let mut page = page_of(&[("local", "This Mac", FIRST_FOUND)]);
    let buttons = |page: &McpPage, size: (usize, usize), scale: f64| page.lay_out(size, scale).parts.iter().filter(|(part, ..)| matches!(part, Part::Button(Spot::TakeAll, ..) | Part::Small(Spot::TakeAll, ..))).count();
    for chosen in [None, Some(Pick::Found("claude".into(), "browser".into())), Some(Pick::Found("claude".into(), "jira".into()))] {
        page.computers[0].chosen = chosen;
        for form in [None, Some(Form::new())] {
            page.computers[0].form = form;
            sizes(|size, scale, place, called| {
                page.inside = Some(place);
                stands_right(&page.lay_out(size, scale), called);
                assert_eq!(buttons(&page, size, scale), 1, "{called}: {:?}", page.computers[0].chosen);
            });
        }
    }
}

/// What a found server is called and runs is told whole, at any width.
#[test]
fn what_an_agent_has_is_read_whole() {
    let mut page = page_of(&[("local", "This Mac", FIRST_FOUND)]);
    let (name, runs) = ("the-database-of-the-shop-read_only_and_only_at_night", "docker registry.example.com/a-company-with-a-long-name/its-database-server:latest");
    let values = ["DATABASE_URI", "THE_NAME_OF_A_VARIABLE_THAT_NOBODY_WOULD_WANT_TO_TYPE_TWICE"];
    let found = &mut page.computers[0].told.as_mut().unwrap().found[0];
    (found.name, found.shown, found.names) = (name.into(), runs.into(), values.map(str::to_owned).to_vec());
    page.computers[0].chosen = Some(Pick::Found("claude".into(), name.into()));
    sizes(|size, scale, place, called| {
        page.inside = Some(place);
        let laid = page.lay_out(size, scale);
        stands_right(&laid, called);
        // Its lines one after another, as they stand beside the list.
        let read = |style: Style| {
            laid.parts
                .iter()
                .filter_map(|(part, _, zone)| match part {
                    Part::Words(words, of, Ink::Label) if *of == style && *zone != Zone::List => Some(words.as_str()),
                    _ => None,
                })
                .collect::<String>()
        };
        assert!(read(Style::Dialog).ends_with(name), "{called}: {}", read(Style::Dialog));
        assert_eq!(read(Style::Mono).replace(' ', ""), format!("{runs}{}", values.concat()).replace(' ', ""), "{called}");
        assert!(laid.parts.iter().all(|(part, r, _)| !matches!(part, Part::Words(words, style, _) if words.contains('•') && wide(*style, words, scale) > r.width)), "{called}: dots are cut");
    });
}

/// The list has room for one of a name, however an agent writes it.
#[test]
fn all_that_can_be_added_are_one_of_each_name() {
    let mut page = page_of(&[("local", "This Mac", FIRST_FOUND)]);
    let found = &mut page.computers[0].told.as_mut().unwrap().found;
    let mut other = found.iter().find(|found| found.name == "context7").unwrap().clone();
    (other.name, other.of) = ("Context7".into(), vec![("codex".into(), "Codex".into())]);
    found.push(other);
    let names = |page: &McpPage| page.computers[0].takeable().into_iter().map(|(_, name)| name).collect::<Vec<_>>();
    assert_eq!(names(&page), ["browser", "context7"]);
    page.inside = Some(Place::of(Section::Mcp, (1200, 1400), 1.));
    let says = said(&page.lay_out((1200, 1400), 1.)).replace('\n', " ");
    assert!(says.contains("have 5 of their own. Add 2 of them here, and every agent on this ") && says.contains("Add 2 Servers"), "{says}");
}

#[test]
fn removing_says_who_loses_it() {
    let mut page = every_state();
    let question = page.removal("local", "postgres", &[]).expect("a question");
    assert_eq!(question.title, "Remove postgres?");
    assert_eq!(question.lines[1].1, "Claude Code and Codex lose it from your next message on. In a Terminal, Claude Code loses it once Moonship starts it again.");
    assert_eq!(page.removal("local", "new", &[]).expect("a question").lines.len(), 1);
    // One that is kept from it in one of its profiles loses it in the other.
    let told = page.computers[0].told.as_mut().unwrap();
    let github = told.servers.iter_mut().find(|server| server.name == "github").unwrap();
    github.used.retain(|used| used.agent == "codex");
    (github.used[0].on, github.used[0].fixed, github.used[0].why) = (false, true, KEPT.into());
    assert_eq!(page.removal("local", "github", &[]).expect("a question").lines[1].1, "Codex loses it from your next message on.");
}

/// What goes is what the server has. Something always does: a removal is a
/// question that Return does not say yes to.
#[test]
fn removing_says_what_goes_with_it() {
    let mut page = every_state();
    let lost = |page: &McpPage, name: &str| page.removal("local", name, &[]).expect("a question").lines.into_iter().filter(|(tone, _)| *tone == Tone::Lost).map(|(_, words)| words).collect::<Vec<_>>();
    assert_eq!(lost(&page, "postgres"), ["Its variables and headers go with it."], "nobody told yet what it has");
    for (name, says) in [("github", "Its variables go with it."), ("new", "Its command goes with it."), ("tracker", "Its headers go with it."), ("linear", "Its address goes with it.")] {
        show(&mut page, server(name));
        assert_eq!(lost(&page, name), [says], "{name}");
    }
}

// --- All computers

fn command(name: &str, words: &[&str], values: &[(&str, &str)]) -> mcp_list::Server {
    let mut server = mcp_list::Server::new(name, mcp_list::Runs::Command(words.iter().map(|word| (*word).to_owned()).collect()));
    server.values = values.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    server
}

/// This Mac with a server in every state, studio with some of them, one that
/// is another there and one that lacks its key, and as many more: one whose
/// Moonship is too old, one whose list does not read, and one that is away.
fn several(count: usize) -> McpPage {
    let fewer = |without: &[&str]| {
        let mut told = Told::parse(EVERY).unwrap();
        told.servers.retain(|server| !without.contains(&server.name.as_str()));
        told.json()
    };
    let studio = fewer(&["postgres", "memory", "new", "slow"]);
    let all = [("local", "This Mac", EVERY), ("studio", "studio", studio.as_str()), ("the-build-computer", "the-build-computer", EVERY), ("shed", "shed", UNREADABLE)];
    let mut page = page_of(&all[..count.min(all.len())]);
    if count > 2 {
        page.computers[2].away = Some(page.computers[2].older());
    }
    page.are_absent((all.len()..count).map(|at| format!("barn-{at}")).collect());
    let github = command("github", &["npx", "-y", "@modelcontextprotocol/server-github"], &[("GITHUB_TOKEN", "made-up-token-0123456789")]);
    page.reads_as("github", &[("local", &github), ("studio", &command("github", &["npx", "-y", "@modelcontextprotocol/server-github"], &[("GITHUB_TOKEN", "")]))]);
    let search = command("search", &["node", "/opt/search/search.mjs"], &[]);
    page.reads_as("search", &[("local", &search), ("studio", &command("search", &["other-search"], &[]))]);
    page.show_all();
    page
}

fn cells(laid: &Laid) -> Vec<(String, &'static str, String)> {
    laid.parts.iter().filter_map(|(part, ..)| if let Part::Cell { server, computer, cell, sentence, .. } = part { Some((format!("{server}@{computer}"), cell.word(), sentence.clone())) } else { None }).collect()
}

/// Every cell is as wide as the others and stands under those of its
/// computer, whatever it says; where they have no room beside a name they go
/// on in the next line, never to the side.
#[test]
fn all_computers_stand_right_at_every_width_and_scale() {
    for count in [2, 5] {
        let mut page = several(count);
        page.refuses("studio", "postgres", "Its list could not be changed: another program changes it at the moment, try it again in a while.");
        sizes(|size, scale, place, at| {
            let called = format!("{count} computers {at}");
            page.inside = Some(place);
            let laid = page.lay_out(size, scale);
            stands_right(&laid, &called);
            let all: Vec<(&str, Rect)> = laid.parts.iter().filter_map(|(part, r, _)| if let Part::Cell { computer, .. } = part { Some((computer.as_str(), *r)) } else { None }).collect();
            assert_eq!(all.len(), 14 * count, "{called}: a cell for each of them");
            for (computer, r) in &all {
                assert_eq!(r.width, all[0].1.width, "{called}");
                assert_eq!(all.iter().find(|(of, _)| of == computer).unwrap().1.x, r.x, "{called}: {computer} is one column");
            }
            assert!(laid.list.is_none() && laid.rect(&Spot::PutAll("postgres".into())).is_some() && laid.rect(&Spot::PutAll("figma".into())).is_none(), "{called}");
        });
        // The page of a server has them, too.
        page.leave_all();
        for name in ["github", "search", "postgres"] {
            show(&mut page, server(name));
            sizes(|size, scale, place, at| {
                page.inside = Some(place);
                let laid = page.lay_out(size, scale);
                stands_right(&laid, &format!("{name} on {count} computers {at}"));
                assert_eq!(cells(&laid).len(), count, "{name} {at}");
            });
        }
    }
}

/// A cell says how a server stands there, in words as well as in its colour.
#[test]
fn a_cell_says_how_a_server_stands_on_a_computer() {
    let mut page = several(5);
    page.inside = Some(Place::of(Section::Mcp, (1200, 800), 1.));
    let laid = page.lay_out((1200, 800), 1.);
    let here = page.computers[0].place();
    let all = cells(&laid);
    for (at, word, says) in [
        ("github@local", "works", format!("github on {here}: works, 12 tools")),
        ("postgres@studio", "empty", "postgres is not on studio".into()),
        ("figma@studio", "failed", "figma on studio failed. The variable FIGMA_TOKEN is not set.".into()),
        ("new@local", "untried", format!("new on {here}: not tried yet")),
        ("linear@studio", "signin", "linear on studio: needs you to sign in".into()),
        ("github@studio", "lacks", "github on studio lacks GITHUB_TOKEN".into()),
        ("search@studio", "different", format!("search on studio is another one than {here}'s: node search.mjs")),
        ("github@the-build-computer", "older", "the-build-computer needs a newer Moonship".into()),
        ("github@barn-4", "away", "barn-4 is not connected".into()),
    ] {
        let cell = all.iter().find(|(of, ..)| of == at).unwrap_or_else(|| panic!("no cell {at}"));
        assert!(cell.1 == word && cell.2.starts_with(&says), "{at}: {cell:?}");
    }
    // What is read to compare them is in nothing that the page says.
    assert!(!page.describe((1200, 800), 1.).contains("made-up-token"));
    // Its tools are said under the pointer.
    let r = laid.rect(&Spot::Cell("github".into(), "local".into())).unwrap();
    assert!(laid.tips.iter().any(|(tip, _, words)| *tip == r && words.ends_with("get_pull_request, get_pull_request_diff, list_commits, list_issues and 4 more")), "{:?}", laid.tips);
}

/// One that was changed here is said of those that have it as it was, and
/// of no other.
#[test]
fn a_change_is_told_of_where_others_have_it_as_it_was() {
    let mut page = page_of(&[("local", "This Mac", EVERY), ("studio", "studio", EVERY), ("pc", "pc", EVERY)]);
    let as_it_was = |key: &str| command("github", &["npx", "github-mcp"], &[("GITHUB_TOKEN", key)]);
    page.reads_as("github", &[("local", &as_it_was("made-up-new")), ("studio", &as_it_was("made-up-old")), ("pc", &as_it_was("made-up-other"))]);
    show(&mut page, server("github"));
    page.inside = Some(Place::of(Section::Mcp, (1200, 800), 1.));
    let says = |page: &McpPage| said(&page.lay_out((1200, 800), 1.));
    assert!(!says(&page).contains("as it was"), "{}", says(&page));
    page.was("local", "github", &as_it_was("made-up-old"));
    assert!(says(&page).contains("studio still has it as it was.") && says(&page).contains("Change It There, Too"), "{}", says(&page));
    // The tick of Remove… takes none that is another one.
    assert_eq!(page.also_have("postgres", "local"), ["studio", "pc"]);
    assert_eq!(page.also_have("github", "local"), Vec::<String>::new());
    let question = page.removal("local", "postgres", &page.also_have("postgres", "local")).expect("a question");
    assert_eq!((question.title.as_str(), question.check), (format!("Remove postgres from {}?", page.computers[0].place()).as_str(), Some(("From studio and pc, too".into(), false))));
}
