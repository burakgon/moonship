use super::*;

const URL: &str = "https://github.com/team/orbit/pull/3";

/// Those that a turn names.
fn all_of(turn: &Item) -> Vec<&J> {
    turn.j.arr(PULLS).iter().collect()
}

fn turn(numbers: &[u64]) -> Item {
    let one = |n: &u64| J::obj().with("url", format!("https://github.com/team/orbit/pull/{n}")).with("repo", "team/orbit").with("number", *n);
    Item::of(J::obj().with("id", "t1").with("kind", "turn").with("end", "done").with(PULLS, J::Arr(numbers.iter().map(one).collect())), 1).unwrap()
}

/// How the program tells number 3, and `more` of it.
fn state(more: &str) -> J {
    J::parse(&format!(r#"{{"pulls":[{{"url":"{URL}","repo":"team/orbit","number":3,"own":true,"title":"Keep the list in its order","state":"open","base":"main","head":"a1","add":64,"del":12,"checks":{{"of":5,"passed":3,"failed":0,"running":2}}{more}}}]}}"#)).unwrap()
}

/// Number 3 in words, in a column so wide.
fn said(state: &J, width: f64) -> String {
    let (lines, left, height) = lines(&all_of(&turn(&[3])), state, &HashMap::new(), false, width);
    assert_eq!((lines.len(), left, height), (1, 0, PAD + HIGH + PAD));
    inside(&lines[0], width);
    lines[0].told()
}

/// No part of a line lies over another or past its end.
fn inside(line: &Line, width: f64) {
    let mut parts: Vec<&Part> = line.parts.iter().collect();
    parts.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    for part in &parts {
        assert!(part.x >= 0. && part.x + part.width <= width + 0.01, "{part:?} in {width}: {line:?}");
        assert!(!parts.iter().any(|other| other.x > part.x && other.x < part.x + part.width - 0.01 && (other.y > 20.) == (part.y > 20.)), "{part:?} in {width}: {line:?}");
    }
}

#[test]
fn a_line_says_how_it_stands_and_offers_the_one_step_that_is_next() {
    let checks = |of: u64, passed: u64, failed: u64| format!(r#","checks":{{"of":{of},"passed":{passed},"failed":{failed},"running":{}}}"#, of - passed - failed);
    // The last of a name counts: `more` stands after what is there.
    let told = |more: &str| said(&J::parse(&state("").text().replace(r#","checks":{"of":5,"passed":3,"failed":0,"running":2}"#, more)).unwrap(), 700.);
    assert_eq!(said(&state(""), 700.), "[open] #3 Keep the list in its order [running] 3 of 5 +64 −12");
    assert_eq!(told(&(checks(5, 4, 1) + r#","next":"fix""#)), "[open] #3 Keep the list in its order [failed] 4 of 5 +64 −12 (Fix)");
    assert_eq!(told(&(checks(5, 5, 0) + r#","next":"merge","methods":["squash","merge"]"#)), "[open] #3 Keep the list in its order [passed] 5 of 5 +64 −12 (Merge)");
    assert_eq!(told(r#","conflict":true,"next":"resolve""#), "[open] #3 Keep the list in its order Conflicts +64 −12 (Resolve)");
    let of = |state: &str, more: &str| J::parse(&self::state(more).text().replace(r#""state":"open""#, &format!(r#""state":"{state}""#))).unwrap();
    assert_eq!(said(&of("draft", r#","next":"ready""#), 700.), "[draft] #3 Keep the list in its order [running] 3 of 5 +64 −12 (Ready)");
    // One that is over has no checks to wait for.
    assert_eq!(said(&of("merged", ""), 700.), "[merged] #3 Keep the list in its order Merged +64 −12");
    assert_eq!(said(&of("closed", ""), 700.), "[closed] #3 Keep the list in its order Closed +64 −12");
    // A step this window does not know, and a merge in no way it knows.
    assert!(!said(&state(r#","next":"praise""#), 700.).contains('('));
    assert!(!said(&state(r#","next":"merge","methods":["knit"]"#), 700.).contains('('));
    // Nothing known yet, or of a server nobody asks.
    assert_eq!(said(&J::obj(), 700.), "[unknown] orbit #3 team/orbit");
    let lab = J::parse(r#"{"url":"https://git.orbit.dev/web/list/-/merge_requests/7","repo":"web/list","number":7}"#).unwrap();
    assert_eq!((called(&lab, true), called(&lab, false)), ("!7".into(), "list !7".into()));
}

#[test]
fn what_has_no_room_beside_its_name_gives_way_in_order_and_nothing_lies_over_another() {
    let of = state(r#","next":"fix""#);
    let shown = |width: f64| said(&of, width);
    let wide = shown(700.);
    assert!(wide.contains("+64") && wide.contains("3 of 5"));
    // Its lines go first, then the words of its checks, then its title.
    let mut before = wide;
    for (least, gone) in [(330., "+64"), (250., "3 of 5"), (150., "Keep")] {
        let width = (least as u32..700).rev().map(f64::from).find(|width| !shown(*width).contains(gone));
        let now = shown(width.unwrap_or_else(|| panic!("{gone} is still there at {least}")));
        assert!(before.contains("Keep"), "{before}");
        before = now;
    }
    assert_eq!(shown(150.), "[open] #3 [running] (Fix)");
    for width in (150..700).step_by(7) {
        shown(f64::from(width));
        said(&J::obj(), f64::from(width));
        // Asked about, its buttons stand below where they have no room.
        let doing = HashMap::from([(URL.to_owned(), Doing { asks: Some("squash"), ..Doing::default() })]);
        let (asked, _, height) = lines(&all_of(&turn(&[3])), &state(r#","next":"merge","methods":["squash"]"#), &doing, false, f64::from(width.max(230)));
        inside(&asked[0], f64::from(width.max(230)));
        assert_eq!(height > 60., asked[0].parts.iter().any(|part| part.y > 20.));
        assert_eq!(asked[0].told(), "[open] Merge #3 into main? (Cancel) (Squash and Merge)");
    }
}

#[test]
fn of_many_the_first_three_show_and_the_rest_at_a_press() {
    let all = turn(&[1, 2, 3, 4, 5]);
    let (some, left, height) = lines(&all_of(&all), &J::obj(), &HashMap::new(), false, 600.);
    assert_eq!((some.len(), left, more(left)), (3, 2, "Show 2 More".into()));
    assert!(at(&some, 40., PAD + 2. * HIGH + 5.).is_some_and(|act| act == Act::Pull("https://github.com/team/orbit/pull/3".into(), Does::Open)));
    assert_eq!(at(&some, 40., height - 10.), None);
    assert_eq!(lines(&all_of(&all), &J::obj(), &HashMap::new(), true, 600.).0.len(), 5);
    assert_eq!(lines(&all_of(&turn(&[1, 2, 3, 4])), &J::obj(), &HashMap::new(), false, 600.).0.len(), 4);
}

#[test]
fn a_press_on_its_button_is_the_step_and_on_the_rest_its_page() {
    let (one, ..) = lines(&all_of(&turn(&[3])), &state(r#","next":"fix""#), &HashMap::new(), false, 600.);
    let press = |x: f64| at(&one, x, PAD + HIGH / 2.);
    assert_eq!(press(600. - 20.), Some(Act::Pull(URL.into(), Does::Next)));
    assert_eq!(press(100.), Some(Act::Pull(URL.into(), Does::Open)));
    assert_eq!(about(&state(r#","author":"ada","review":"approved""#).arr(PULLS)[0]), "team/orbit #3 by ada · Open · 3 of 5 checks passed, 2 running · Approved");
}

/// The steps, as the chat's program is asked for them.
#[cfg(target_os = "linux")]
mod asked {
    use super::super::super::asking::tests::heard::{chat, hears};
    use super::*;

    fn told(talk: &mut Talk, more: &str) {
        hears(talk, &[format!(r#"{{"n":2,"set":[{}],"state":{}}}"#, turn(&[3]).j.text(), state(more).text())]);
        talk.rows(600.);
    }

    /// The line of number 3 as it is laid out now.
    fn line(talk: &mut Talk) -> String {
        let built = talk.rows(600.);
        built.rows.iter().find_map(|row| if let Body::Pulls { lines, .. } = &row.body { Some(lines[0].told()) } else { None }).unwrap()
    }

    fn asked(talk: &Talk) -> Vec<(String, J)> {
        talk.asked.iter().filter(|(_, request)| request.str("do") == Some("pull")).cloned().collect()
    }

    /// As long after the last press as it takes for one to be another.
    fn later(talk: &mut Talk) {
        talk.opened.pull_pressed = talk.opened.pull_pressed.take().map(|(url, at)| (url, at - CLICK));
    }

    /// A press on number 3, a while after the last.
    fn presses(talk: &mut Talk, does: Does) {
        later(talk);
        talk.pull_press(URL, does);
    }

    /// The question of a merge has its answer where the button was that asks
    /// it, and a line whose button is gone is its page: the second press of a
    /// double click, quick or slow, is for neither.
    #[test]
    fn a_double_click_on_a_line_does_what_its_first_press_did_and_no_more() {
        let talk = &mut chat();
        let click = |talk: &mut Talk, does: Does, clicks: usize| {
            talk.mouse_down(Some(press(URL, does)), false, clicks);
            talk.mouse_up(Some(press(URL, does)));
        };
        let opened = |talk: &Talk| talk.wants.iter().filter(|want| matches!(want, Want::Pull(..))).count();
        let merge = r#","next":"merge","methods":["squash"]"#;
        told(talk, merge);
        click(talk, Does::Next, 1);
        for (clicks, slow) in [(2, false), (1, false), (2, true)] {
            if slow {
                later(talk);
            }
            click(talk, Does::Merge, clicks);
            assert!(asked(talk).is_empty() && line(talk).ends_with("Merge #3 into main? (Cancel) (Squash and Merge)"), "{clicks} {slow}: {}", line(talk));
        }
        // A press of its own a moment later merges, once.
        click(talk, Does::Merge, 1);
        assert_eq!((asked(talk).len(), asked(talk)[0].1.str("what")), (1, Some("merge")));
        click(talk, Does::Open, 2);
        click(talk, Does::Open, 1);
        later(talk);
        click(talk, Does::Merge, 1);
        assert_eq!((asked(talk).len(), opened(talk)), (1, 0));
        // Nor does it open the page where the step went, or was thought better
        // of; a press of its own does.
        let talk = &mut chat();
        told(talk, r#","next":"ready""#);
        click(talk, Does::Next, 1);
        assert!(line(talk).starts_with("[at work]"));
        for clicks in [2, 1] {
            click(talk, Does::Open, clicks);
        }
        assert_eq!((asked(talk).len(), opened(talk)), (1, 0));
        let talk = &mut chat();
        told(talk, merge);
        click(talk, Does::Next, 1);
        later(talk);
        click(talk, Does::Leave, 1);
        assert!(line(talk).ends_with("(Merge)"));
        for clicks in [2, 1] {
            click(talk, Does::Open, clicks);
        }
        assert_eq!(opened(talk), 0);
        later(talk);
        click(talk, Does::Open, 1);
        assert_eq!((asked(talk).len(), opened(talk)), (0, 1));
    }

    #[test]
    fn a_merge_is_asked_about_first_and_done_at_the_commits_that_are_seen() {
        let talk = &mut chat();
        told(talk, r#","next":"merge","methods":["squash","rebase"]"#);
        assert!(line(talk).ends_with("(Merge)"), "{}", line(talk));
        presses(talk, Does::Next);
        assert!(line(talk).ends_with("Merge #3 into main? (Cancel) (Squash and Merge)") && asked(talk).is_empty());
        presses(talk, Does::Leave);
        assert!(line(talk).ends_with("(Merge)"));
        // In a way of one's own choice; twice pressed is once done.
        assert_eq!(talk.ways_of(URL), [("Squash and Merge…".to_owned(), Does::Ask("squash")), ("Rebase and Merge…".to_owned(), Does::Ask("rebase"))]);
        presses(talk, Does::Ask("rebase"));
        presses(talk, Does::Merge);
        presses(talk, Does::Merge);
        presses(talk, Does::Next);
        let went = asked(talk);
        assert_eq!(went.len(), 1);
        assert_eq!((went[0].1.str("what"), went[0].1.str("how"), went[0].1.str("head"), went[0].1.str("of")), (Some("merge"), Some("rebase"), Some("a1"), Some(URL)));
        assert!(line(talk).starts_with("[at work]") && !line(talk).contains('('));
        // Done, it is at work until it is told merged.
        hears(talk, &[format!(r#"{{"re":"{}","ok":true}}"#, went[0].0)]);
        assert!(line(talk).starts_with("[at work]"));
        hears(talk, &[format!(r#"{{"state":{}}}"#, state("").text().replace(r#""state":"open""#, r#""state":"merged""#))]);
        assert_eq!(line(talk), "[merged] #3 Keep the list in its order Merged +64 −12");
        assert!(talk.opened.pulls.is_empty());
    }

    /// The chat is looked at once that moment is over, also where nothing is
    /// told and nothing drawn by then.
    #[test]
    fn a_step_that_was_done_and_changed_nothing_is_a_button_again_after_a_moment() {
        let talk = &mut chat();
        told(talk, r#","next":"ready""#);
        presses(talk, Does::Next);
        hears(talk, &[format!(r#"{{"re":"{}","ok":true}}"#, asked(talk)[0].0)]);
        talk.conv.stands_at(talk.conv.now());
        talk.conv.later(COMES.as_millis() as f64 - 1000.);
        assert!(!talk.poll() && line(talk).starts_with("[at work]"));
        talk.conv.later(1005.);
        assert!(talk.poll() && !talk.poll());
        assert!(line(talk).ends_with("(Ready)"), "{}", line(talk));
    }

    #[test]
    fn what_was_not_done_says_why_under_its_line_until_the_next_press() {
        let talk = &mut chat();
        told(talk, r#","next":"ready""#);
        presses(talk, Does::Next);
        let went = asked(talk);
        assert_eq!(went[0].1.str("what"), Some("ready"));
        hears(talk, &[format!(r#"{{"re":"{}","error":"GitHub did not take it."}}"#, went[0].0)]);
        assert!(line(talk).ends_with("(Ready) GitHub did not take it."), "{}", line(talk));
        presses(talk, Does::Next);
        assert!(line(talk).starts_with("[at work]") && asked(talk).len() == 1, "{}", line(talk));
    }

    #[test]
    fn the_task_for_the_agent_stands_in_the_field_to_be_read_first() {
        let talk = &mut chat();
        told(talk, r#","next":"fix""#);
        talk.composer.set("And be quick.");
        presses(talk, Does::Next);
        let went = asked(talk);
        hears(talk, &[format!(r#"{{"re":"{}","ok":true,"text":"Checks failed on pull request #3."}}"#, went[0].0)]);
        assert!(talk.composer.text().contains("And be quick.") && talk.composer.text().contains("Checks failed on pull request #3."));
        assert!(!talk.asked.iter().any(|(_, request)| request.str("do") == Some("send")));
        assert!(line(talk).ends_with("(Fix)"));
    }

    #[test]
    fn a_question_goes_with_what_it_was_about_and_no_step_is_begun_while_the_computer_is_away() {
        let talk = &mut chat();
        told(talk, r#","next":"merge","methods":["squash"]"#);
        presses(talk, Does::Next);
        told(talk, r#","next":"fix""#);
        assert!(line(talk).ends_with("(Fix)"), "{}", line(talk));
        let hit = |does| press(URL, does);
        assert!(!talk.off(&hit(Does::Next)) && of(&hit(Does::Next)) == Some(URL));
        talk.hear(vec![super::super::super::line::Heard::Lost("The connection to the chat was lost.".into())]);
        assert!(talk.off(&hit(Does::Next)) && !talk.off(&hit(Does::Open)));
        assert_eq!(talk.tip_of_pull(URL, Does::Open).as_deref(), Some("team/orbit #3 · Open · 3 of 5 checks passed, 2 running"));
    }

    #[test]
    fn one_is_added_to_a_chat_and_removed_from_it_where_its_program_knows_that() {
        let talk = &mut chat();
        told(talk, "");
        assert_eq!(talk.keeps(URL), None);
        talk.conv.hello.set(PULLS, true);
        let other = "https://github.com/team/orbit/pull/9";
        assert_eq!((talk.keeps(URL), talk.keeps(other)), (Some(("Remove from Chat", Does::Remove)), Some(("Add to Chat", Does::Add))));
        presses(talk, Does::Remove);
        talk.pull_press(other, Does::Add);
        let went: Vec<_> = asked(talk).iter().map(|(_, request)| (request.str("what").unwrap().to_owned(), request.str("of").unwrap().to_owned())).collect();
        assert_eq!(went, [("unlink".to_owned(), URL.to_owned()), ("link".to_owned(), other.to_owned())]);
    }

    #[test]
    fn news_of_failed_checks_has_the_step_that_helps_and_says_why_it_was_not_done() {
        let talk = &mut chat();
        told(talk, r#","next":"fix""#);
        hears(talk, &[format!(r##"{{"n":3,"set":[{{"id":"n1","kind":"note","at":9,"tone":"plain","of":"pull","text":"Checks failed on #3 at a1.","url":"{URL}","repo":"team/orbit","number":3,"own":true,"says":"failed","commit":"a1","when":1798446262000}}]}}"##)]);
        let note = |talk: &mut Talk| {
            let built = talk.rows(600.);
            let row = built.rows.iter().find_map(|row| if let Body::Note { laid, tone, actions } = &row.body { Some((laid.clone(), tone.clone(), actions.clone())) } else { None });
            let (laid, tone, actions) = row.unwrap();
            let words: Vec<String> = laid.lines.iter().map(|line| line.runs.iter().map(|run| run.text.as_str()).collect()).collect();
            (words.join("|"), tone, actions.into_iter().map(|(id, name)| format!("{id} {name}")).collect::<Vec<_>>().join(", "))
        };
        let fails = |words: &str, button: &str| (words.to_owned(), "pull-failed".to_owned(), button.to_owned());
        assert_eq!(note(talk), fails("Checks failed on #3 at a1.", "pull-fix Fix"));
        assert_eq!(talk.conv.said("n1"), Some(1_798_446_262_000.));
        let hit = |action: &str| Hit::Act(Act::Note("n1".into(), action.into()));
        assert!(!talk.off(&hit(news::FIX)));
        assert!(talk.press_news("n1", news::FIX) && !talk.press_news("n1", "start"));
        assert_eq!(note(talk), fails("Checks failed on #3 at a1.", "pull-fixing Fix"));
        assert!(talk.off(&hit("pull-fixing")));
        talk.press_news("n1", "pull-fixing");
        let went = asked(talk);
        assert_eq!((went.len(), went[0].1.str("what")), (1, Some("fix")));
        hears(talk, &[format!(r#"{{"re":"{}","error":"GitHub did not answer."}}"#, went[0].0)]);
        assert_eq!(note(talk), fails("Checks failed on #3 at a1.|GitHub did not answer.", "pull-fix Fix"));
        // The agent mended them: nothing is left to fix.
        told(talk, r#","next":"merge","methods":["squash"]"#);
        assert_eq!(note(talk), fails("Checks failed on #3 at a1.", ""));
    }
}
