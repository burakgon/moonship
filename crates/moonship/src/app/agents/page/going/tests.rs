use super::super::tests::lab;
use super::*;
use crate::app::agents::tests::version;
use crate::app::settings_screen::{Place, Section as Settings};

const WIDE: (usize, usize) = (2720, 1700);

/// One of `profile`, as a computer tells it.
fn one(id: u32, profile: &str, title: &str, state: State) -> Entry {
    let terminal = (!state.to_begin() && !matches!(state, State::Done | State::Cut(_))).then_some(40 + id);
    Entry { id, profile: profile.into(), profiles: vec![profile.into()], title: title.into(), from: "0.178.0".into(), to: "0.179.0".into(), state, terminal, ..Entry::default() }
}

/// The page of the lab in Settings, whose two computers keep their updates.
fn page(size: (usize, usize), scale: f64) -> Agents {
    let mut page = lab();
    page.inside = Some(Place::of(Settings::Profiles, size, scale));
    page.sections.iter_mut().for_each(|section| section.keeps = true);
    page
}

fn within(inner: &Rect, outer: &Rect) -> bool {
    inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.width <= outer.x + outer.width && inner.y + inner.height <= outer.y + outer.height
}

fn tell(page: &mut Agents, at: usize, entries: &[Entry]) {
    page.sections[at].take_updates(&updates::told(entries));
}

fn every() -> Vec<State> {
    vec![
        State::Waits(2),
        State::Queued,
        State::Runs,
        State::Asks("Password:".into()),
        State::Quiet(2),
        State::Failed("/usr/local/lib/node_modules belongs to another user. Run the command yourself with sudo".into()),
        State::Cut("the computer restarted".into()),
        State::Done,
    ]
}

/// The words of the buttons of the place over the list.
fn buttons(page: &Agents, size: (usize, usize)) -> Vec<&'static str> {
    page.lay_out(size, 2.).going.buttons.iter().map(|(_, words, ..)| *words).collect()
}

#[test]
fn each_state_is_said_in_its_row_with_what_can_be_done_about_it() {
    let mut page = page(WIDE, 2.);
    let mut seen = |state: State| {
        tell(&mut page, 0, &[one(1, "codex", "Codex", state), one(2, "pi", "Pi", State::Queued)]);
        let said = page.describe(WIDE, 2.);
        let row = said.lines().find(|line| line.starts_with("agents-going-row local.codex ")).unwrap_or_else(|| panic!("{said}")).to_owned();
        let list = said.lines().find(|line| line.starts_with("agents-account local.codex ")).unwrap().to_owned();
        let mine: Vec<String> = said.lines().filter(|line| line.starts_with("button agents-update-") && line.contains(" local.codex ")).filter_map(|line| Some(line.split_once(" | ")?.1.to_owned())).collect();
        let (marked, says) = (row.split_whitespace().nth(6).unwrap().to_owned(), row.rsplit(" | ").next().unwrap().to_owned());
        (marked, says, mine.join(", "), list.split(" | ").nth(2).unwrap().to_owned())
    };
    let is = |marked: &str, says: &str, buttons: &str, list: &str| (marked.to_owned(), says.to_owned(), buttons.to_owned(), list.to_owned());
    assert_eq!(seen(State::Waits(2)), is("waits", "Waits for 2 agents at work", "Update Now, Don’t Update", "Plus · Waits for 2 agents at work"));
    assert_eq!(seen(State::Queued), is("waits", "Waits for its turn", "Don’t Update", "Plus · Waits for its turn"));
    assert_eq!(seen(State::Runs), is("turns", "Updating to 0.179.0…", "", "Plus · Updating to 0.179.0…"));
    assert_eq!(seen(State::Asks("Password:".into())), is("asks", "It asks “Password:”", "Answer…", "Plus · It asks something"));
    assert_eq!(seen(State::Quiet(2)), is("asks", "Nothing from it for 2 minutes", "Open Terminal", "Plus · Updating to 0.179.0…"));
    // One that did not go through is behind as before, and says why.
    assert_eq!(seen(State::Failed("There is no room on the disk".into())), is("failed", "There is no room on the disk.", "Show Output, Try Again", "Plus · 0.178.0 → 0.179.0"));
    assert_eq!(seen(State::Cut("the computer restarted".into())), is("failed", "Not finished: the computer restarted", "Try Again", "Plus · 0.178.0 → 0.179.0"));
    // What came of this one is not known, and its row says no more than that.
    assert_eq!(seen(State::Failed(updates::UNHEARD.into())), is("failed", "It ended without saying how it went.", "Show Output, Try Again", "Plus · 0.178.0 → 0.179.0"));
    // The new version, for as long as it is told.
    assert_eq!(seen(State::Done), is("updated", "Updated", "", "Plus · 0.179.0"));
}

#[test]
fn nothing_of_it_overlaps_or_runs_out_in_any_window_and_the_list_keeps_its_part() {
    let apart = |one: &Rect, other: &Rect| one.x + one.width <= other.x || other.x + other.width <= one.x || one.y + one.height <= other.y || other.y + other.height <= one.y;
    for scale in [1., 1.25, 2.] {
        for (width, height) in [(1600., 1000.), (1280., 800.), (900., 700.), (640., 600.), (480., 600.), (360., 640.)] {
            let size = ((width * scale) as usize, (height * scale) as usize);
            for (here, there) in [(1, 0), (2, 0), (3, 2), (5, 5)] {
                for state in every() {
                    let mut page = page(size, scale);
                    let of = |n: u32| (0..n).map(|id| one(id + 1, ["codex", "pi", "claude", "agy", "claude@work"][id as usize], "Claude Code", if id == 0 { state.clone() } else { State::Queued })).collect::<Vec<_>>();
                    tell(&mut page, 0, &of(here));
                    tell(&mut page, 1, &of(there));
                    let said = format!("{width}×{height}@{scale} {here}+{there} {state:?}");
                    let layout = page.lay_out(size, scale);
                    let going = &layout.going;
                    assert!(within(&going.r#box, &layout.sheet) && within(&going.view, &going.r#box), "{said}: {:?} in {:?}", going.r#box, layout.sheet);
                    // The list and the profile stand under it, with a third of the page.
                    let under = layout.sheet.height - (layout.head.y + layout.head.height - layout.sheet.y);
                    assert!(layout.body.y >= going.rect.y + going.rect.height && (layout.body.height * 10 >= under * 3 || layout.body.height > (300. * scale) as i32 || height < 700.), "{said}: {} of {under}", layout.body.height);
                    assert!(layout.rows.iter().all(|(_, r)| r.y >= layout.body.y), "{said}");
                    for (n, (spot, words, _, r)) in going.buttons.iter().enumerate() {
                        assert!(r.x >= going.r#box.x && r.x + r.width <= going.r#box.x + going.r#box.width, "{said}: {spot:?} {r:?}");
                        assert!(r.width >= wide(Style::Entry, words, scale) + (16. * scale) as i32, "{said}: {spot:?}");
                        assert!(going.buttons[n + 1..].iter().all(|(.., other)| apart(r, other)) && going.away.is_none_or(|away| apart(&away, r)), "{said}: {spot:?}");
                    }
                    // The words of a row end before its buttons, with room for its name.
                    for (line, r) in &going.lines {
                        if let Line::Entry(row) = line {
                            // All its words can be read, beside its buttons or over the whole box.
                            let section = &page.sections[row.at];
                            let entry = section.numbered(row.id).unwrap();
                            let mut begin = r.x + ((12. + SIGN + 11.) * scale) as i32;
                            let mut name = wide(Style::Quiet, &entry.title, scale);
                            // In a row of one line they stand after its name.
                            if let Some((says, versions)) = row.line {
                                name += if versions { (8. * scale) as i32 + wide(Style::Message, &entry.versions(), scale) } else { 0 };
                                assert!(row.under.is_empty() && begin + name < says, "{said}");
                                begin = says;
                                name = 0;
                            }
                            let room = if row.under.is_empty() { row.end } else { r.x + r.width } - begin - (SAYS * scale) as i32;
                            let lines = if row.under.is_empty() { vec![entry.says()] } else { row.under.clone() };
                            assert_eq!(lines.join(" "), entry.says(), "{said}");
                            assert!(lines.len() <= MOST && lines.iter().all(|line| wide(Style::Message, line, scale) <= room), "{said}: {lines:?} in {room}");
                            assert!(begin + name <= row.end, "{said}");
                            let mine = |spot: &Spot| matches!(spot, Spot::Going(_, s, e) if (*s, *e) == (row.at, row.id));
                            let under = r.y + ((UNDER + WORDS * row.under.len() as f64) * scale) as i32;
                            assert!(going.buttons.iter().filter(|(spot, ..)| mine(spot)).all(|(.., b)| (b.x > row.end || b.y >= under) && within(b, r)), "{said}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_row_does_not_change_its_height_or_its_place_as_its_state_does() {
    for size in [WIDE, (1520, 1520), (960, 1520)] {
        let mut page = page(size, 2.);
        let mut stands = Vec::new();
        // On a narrow page a reason takes the lines it needs.
        for state in every().into_iter().filter(|state| size == WIDE || !matches!(state, State::Failed(_))) {
            tell(&mut page, 0, &[one(1, "codex", "Codex", state), one(2, "pi", "Pi", State::Queued)]);
            let layout = page.lay_out(size, 2.);
            stands.push((layout.body, layout.going.lines.iter().map(|(_, r)| *r).collect::<Vec<_>>()));
        }
        assert!(stands.windows(2).all(|two| two[0] == two[1]), "{size:?}: {stands:?}");
        // Alone, it has as much room when it went well as when it ran.
        let alone = |page: &mut Agents, state: State| {
            tell(page, 0, &[one(1, "codex", "Codex", state)]);
            page.lay_out(size, 2.).body
        };
        assert_eq!(alone(&mut page, State::Runs), alone(&mut page, State::Done), "{size:?}");
    }
}

/// Eight on two computers, as many as most have: each takes one line, none
/// is out of sight, and what one says of itself moves no other, but where
/// it needs the person.
#[test]
fn many_at_once_take_a_line_each_and_all_of_them_are_in_sight() {
    let mut page = page(WIDE, 2.);
    let of = |state: State| [("claude", "Claude Code"), ("codex", "Codex"), ("opencode", "OpenCode"), ("pi", "Pi")].into_iter().zip(1..).map(|((id, title), n)| one(n, id, title, if n == 1 { state.clone() } else { State::Queued })).collect::<Vec<_>>();
    let mut stands = Vec::new();
    for state in [State::Queued, State::Runs, State::Done] {
        tell(&mut page, 0, &of(state.clone()));
        tell(&mut page, 1, &of(state));
        let going = page.lay_out(WIDE, 2.).going;
        assert_eq!((going.room(2.), going.lines.len()), (0., 10), "{:?} {:?}", going.r#box, going.view);
        stands.push(going.lines.iter().map(|(_, r)| *r).collect::<Vec<_>>());
    }
    assert!(stands.windows(2).all(|two| two[0] == two[1]), "{stands:?}");
    let high = |page: &Agents| page.lay_out(WIDE, 2.).going.lines.iter().map(|(_, r)| r.height).collect::<Vec<_>>();
    assert_eq!(high(&page), [52, 64, 64, 64, 64, 52, 64, 64, 64, 64]);
    tell(&mut page, 1, &of(State::Failed("The disk is full. Make room, then try again".into())));
    assert_eq!(high(&page), [52, 64, 64, 64, 64, 52, 96, 64, 64, 64]);
    // Fewer have room for two lines each.
    tell(&mut page, 1, &of(State::Queued)[..1]);
    tell(&mut page, 0, &of(State::Runs)[..2]);
    assert_eq!(high(&page), [52, 96, 96, 52, 96]);
    // On a narrow page how many are done is said, and where is not.
    tell(&mut page, 0, &of(State::Done));
    page.inside = Some(Place::of(Settings::Profiles, (720, 1280), 2.));
    let said = page.describe((720, 1280), 2.);
    assert!(said.contains(" | Updating 5 agents | 1 of 5 done\n"), "{said}");
}

#[test]
fn a_computer_where_all_went_well_takes_one_line_while_others_go_on() {
    let mut page = page(WIDE, 2.);
    let place = |page: &Agents, size: (usize, usize)| page.describe(size, 2.).lines().find(|line| line.starts_with("agents-going-place local ")).unwrap().split_once(" | ").unwrap().1.split_once(" | ").map(|(_, words)| words.to_owned());
    tell(&mut page, 0, &[one(1, "claude", "Claude Code", State::Done), one(2, "codex", "Codex", State::Runs)]);
    tell(&mut page, 1, &[one(1, "pi", "Pi", State::Queued)]);
    assert_eq!(place(&page, WIDE), None);
    let done = |id: u32, profile: &str, title: &str| one(id, profile, title, State::Done);
    tell(&mut page, 0, &[done(1, "claude", "Claude Code"), done(2, "codex", "Codex"), Entry { kind: Kind::Install, ..done(3, "agy", "Antigravity") }]);
    assert_eq!(place(&page, WIDE).as_deref(), Some("Claude Code and Codex are updated, Antigravity is installed"));
    assert_eq!(page.lay_out(WIDE, 2.).going.lines.len(), 3);
    // Where that has no room, how many.
    page.inside = Some(Place::of(Settings::Profiles, (720, 1280), 2.));
    assert_eq!(place(&page, (720, 1280)).as_deref(), Some("3 agents are updated"));
}

/// Where they scroll, one that asks or did not go through comes into sight
/// by itself, and is left where it is once the person scrolls.
#[test]
fn what_begins_to_need_the_person_comes_into_sight() {
    let size = (1520, 1200);
    let mut page = page(size, 2.);
    let of = |state: State| ["codex", "pi", "claude", "agy", "claude@work"].into_iter().zip(1..).map(|(id, n)| one(n, id, "Claude Code", if n == 4 { state.clone() } else { State::Queued })).collect::<Vec<_>>();
    let waker = Waker::default();
    let sight = |page: &Agents| {
        let going = page.lay_out(size, 2.).going;
        let (_, r) = going.lines.iter().find(|(line, _)| matches!(line, Line::Entry(row) if (row.at, row.id) == (1, 4))).unwrap().clone();
        assert!(going.top >= 0. && going.top <= going.room(2.));
        r.y >= going.view.y && r.y + r.height <= going.view.y + going.view.height
    };
    for at in [0, 1] {
        page.hear(at, Some(&updates::told(&of(State::Runs))), &waker);
    }
    assert!(!sight(&page));
    page.hear(1, Some(&updates::told(&of(State::Asks("Password:".into())))), &waker);
    assert!(sight(&page));
    // Fewer than before: nothing is scrolled further than there is.
    page.hear(0, Some(&updates::told(&of(State::Runs)[..1])), &waker);
    assert!(sight(&page));
}

/// One that failed while others go on is tried again in its own row; with
/// all of them over, the button at the head counts it again.
#[test]
fn what_failed_is_not_offered_twice_while_others_go_on() {
    let mut page = page(WIDE, 2.);
    let failed = State::Failed("The disk is full. Make room, then try again".into());
    tell(&mut page, 0, &[one(1, "codex", "Codex", failed.clone()), one(2, "pi", "Pi", State::Runs)]);
    assert!(page.behind().is_empty() && page.lay_out(WIDE, 2.).rect(&page, &Spot::UpdateAll).is_none());
    assert_eq!(buttons(&page, WIDE), ["Show Output", "Try Again"]);
    tell(&mut page, 0, &[one(1, "codex", "Codex", failed), one(2, "pi", "Pi", State::Done)]);
    assert_eq!(page.behind(), [(0, vec!["codex".to_owned()])]);
}

#[test]
fn all_that_went_well_is_one_line_that_goes_by_itself_and_what_did_not_stands() {
    let mut page = page(WIDE, 2.);
    let line = |page: &Agents| page.describe(WIDE, 2.).lines().find(|line| line.starts_with("agents-going ")).map(|line| line.split_once(" | ").unwrap().1.to_owned());
    tell(&mut page, 0, &[Entry { kept: 2, ..one(1, "codex", "Codex", State::Done) }]);
    assert!(page.all_well());
    assert_eq!(line(&page).as_deref(), Some("Codex is updated to 0.179.0 on this Mac | 2 running agents have it from their next start").map(|said| if cfg!(target_os = "macos") { said } else { "Codex is updated to 0.179.0 on this computer | 2 running agents have it from their next start" }));
    assert!(page.lay_out(WIDE, 2.).going.lines.is_empty());
    // On a narrow page what comes after it stands under it.
    let size = (720, 1280);
    assert!(!page.lay_out(WIDE, 2.).going.whole.unwrap().0.below);
    page.inside = Some(Place::of(Settings::Profiles, size, 2.));
    let (whole, r) = page.lay_out(size, 2.).going.whole.unwrap();
    assert!(whole.below && whole.words.starts_with("Codex is updated to 0.179.0 on this ") && r.height == 112, "{whole:?} {r:?}");
    page.inside = Some(Place::of(Settings::Profiles, WIDE, 2.));
    tell(&mut page, 1, &[one(1, "claude", "Claude Code", State::Done), one(2, "pi", "Pi", State::Done)]);
    assert_eq!(line(&page).as_deref(), Some("3 agents are updated on 2 computers | 2 running agents have it from their next start"));
    // One that did not go through keeps all of them there, with a cross.
    tell(&mut page, 1, &[one(1, "claude", "Claude Code", State::Done), one(2, "pi", "Pi", State::Failed("no network".into()))]);
    assert!(!page.all_well());
    assert_eq!(line(&page).as_deref(), Some("2 of 3 agents were updated on 2 computers | "));
    let layout = page.lay_out(WIDE, 2.);
    assert!(layout.rect(&page, &Spot::Away).is_some() && layout.going.lines.len() == 4);
    // While one goes on there is none.
    tell(&mut page, 1, &[one(1, "claude", "Claude Code", State::Done), one(2, "pi", "Pi", State::Runs)]);
    assert_eq!(line(&page).as_deref(), Some("Updating 3 agents on 2 computers | 2 of 3 done"));
    assert!(page.lay_out(WIDE, 2.).rect(&page, &Spot::Away).is_none());
}

#[test]
fn one_filled_button_is_in_sight_the_answer_before_the_update_of_the_rest() {
    let mut page = page(WIDE, 2.);
    let filled = |page: &Agents| {
        let layout = page.lay_out(WIDE, 2.);
        let head = usize::from(layout.page_head.spots.rect(page::Part::Main).is_some());
        head + layout.going.buttons.iter().filter(|(_, _, look, _)| *look == Look::Primary).count()
    };
    page.sections[0].connection.keep("agy", None, Some(version("1.6.0", "1.7.0", "behind", "/agy", "agy update", true)));
    assert_eq!(filled(&page), 1);
    for state in every() {
        tell(&mut page, 0, &[one(1, "codex", "Codex", state.clone())]);
        assert_eq!(filled(&page), 1, "{state:?}");
    }
    tell(&mut page, 0, &[one(1, "codex", "Codex", State::Asks(String::new()))]);
    assert_eq!(buttons(&page, WIDE), ["Answer…"]);
}

#[test]
fn update_counts_every_computer_and_says_so_where_there_is_more_than_one() {
    let behind = || Some(version("0.178.0", "0.179.0", "behind", "/usr/local/bin/x", "x update", true));
    let mut page = page(WIDE, 2.);
    let said = |page: &Agents, size: (usize, usize)| page.describe(size, 2.).lines().find(|line| line.starts_with("button agents-update-all ")).map(|line| line.rsplit(" | ").next().unwrap().to_owned());
    // One computer alone: Codex, as Moonship does not update Pi there.
    assert_eq!(said(&page, WIDE).as_deref(), Some("Update 1 Agent"));
    assert!(page.lay_out(WIDE, 2.).rect(&page, &Spot::UpdateWhere).is_none());
    page.sections[1].versions = true;
    page.sections[1].connection.keep("claude", None, behind());
    assert_eq!(said(&page, WIDE).as_deref(), Some("Update 2 Agents on 2 Computers"));
    assert_eq!(page.update_places(), [("local".to_owned(), format!("On {} · 1", if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" })), ("studio".to_owned(), "On studio · 1".to_owned())]);
    assert!(page.lay_out(WIDE, 2.).rect(&page, &Spot::UpdateWhere).is_some());
    // Where the head is too narrow for all of it, shorter before anything
    // else goes.
    let narrow = (1500, 1400);
    page.inside = Some(Place::of(Settings::Profiles, narrow, 2.));
    assert_eq!(said(&page, narrow).as_deref(), Some("Update 2 Agents"));
    page.inside = Some(Place::of(Settings::Profiles, WIDE, 2.));
    // Another computer's alone, while that is not the tab in front.
    page.sections[0].connection.keep("codex", None, None);
    assert_eq!(said(&page, WIDE).as_deref(), Some("Update 1 Agent on studio"));
    page.tab = 1;
    assert_eq!(said(&page, WIDE).as_deref(), Some("Update 1 Agent"));
    // One of an earlier Moonship is not counted with the others, and has its
    // own button on its own tab.
    page.sections[1].keeps = false;
    assert!(page.behind().is_empty());
    assert_eq!(said(&page, WIDE).as_deref(), Some("Update 1 Agent"));
    page.tab = 0;
    assert_eq!(said(&page, WIDE), None);
}

/// The bar at the window's bottom has its words from here.
#[test]
fn the_bar_counts_what_the_button_counts_and_names_a_computer_where_it_is_not_the_one_in_front() {
    let behind = || Some(version("0.178.0", "0.179.0", "behind", "/usr/local/bin/x", "x update", true));
    let mut page = page(WIDE, 2.);
    page.sections[1].versions = true;
    let said = |page: &Agents| -> Vec<(String, String)> {
        let offered = offered(&page.sections);
        assert_eq!(offered.iter().map(|offered| offered.agents.len()).sum::<usize>(), page.behind().iter().map(|(_, ids)| ids.len()).sum::<usize>());
        offered.into_iter().map(|offered| (offered.on, offered.agents.join(", "))).collect()
    };
    let is = |on: &str, agents: &str| (on.to_owned(), agents.to_owned());
    assert_eq!(said(&page), [is("", "Codex 0.178.0 → 0.179.0")]);
    page.sections[1].connection.keep("claude", None, behind());
    assert_eq!(said(&page), [is("This Mac", "Codex 0.178.0 → 0.179.0"), is("studio", "Claude Code 0.178.0 → 0.179.0")]);
    // One that failed among them has its Try Again alone while others go on.
    tell(&mut page, 0, &[one(1, "codex", "Codex", State::Failed("The download failed".into()))]);
    tell(&mut page, 1, &[one(1, "claude", "Claude Code", State::Runs)]);
    assert!(said(&page).is_empty());
    tell(&mut page, 1, &[]);
    page.sections[0].connection.keep("codex", None, None);
    assert_eq!(said(&page), [is("studio", "Claude Code 0.178.0 → 0.179.0")]);
    // One of an earlier Moonship is counted in front alone, by its own button.
    page.sections[1].keeps = false;
    assert!(said(&page).is_empty());
    page.sections.swap(0, 1);
    assert_eq!(offered(&page.sections), [Offered { on: String::new(), agents: vec!["Claude Code 0.178.0 → 0.179.0".into()] }]);
}

#[test]
fn the_bar_says_what_goes_on_or_needs_the_person_on_whichever_computer_it_is() {
    let mut page = page(WIDE, 2.);
    let mut said = |here: &[Entry], there: &[Entry], away: bool| {
        tell(&mut page, 0, here);
        tell(&mut page, 1, there);
        (page.sections[1].lost, page.sections[1].wanted) = (away, away);
        goes(&page.sections).map(|goes| (goes.word, goes.tip, goes.asks))
    };
    let is = |word: &str, tip: &str, asks: bool| Some((word.to_owned(), tip.to_owned(), asks));
    let codex = |state: State| one(1, "codex", "Codex", state);
    let claude = |state: State| one(1, "claude", "Claude Code", state);
    assert_eq!(said(&[codex(State::Runs)], &[], false), is("Updating Codex…", "Codex: Updating to 0.179.0…", false));
    assert_eq!(said(&[codex(State::Done)], &[claude(State::Runs)], false), is("Updating 2 of 2…", "Claude Code on studio: Updating to 0.179.0…", false));
    assert_eq!(said(&[], &[claude(State::Waits(2))], false), is("1 update waits", "Claude Code on studio: Waits for 2 agents at work", false));
    assert_eq!(said(&[codex(State::Runs)], &[claude(State::Asks("Password:".into()))], false).map(|(word, _, asks)| (word, asks)), Some(("An update asks something".into(), true)));
    // Away it neither failed nor is it done, and nobody can answer it.
    assert_eq!(said(&[codex(State::Done)], &[claude(State::Asks("Password:".into()))], true), is("1 update waits", "Claude Code: studio does not answer. It goes on there.", false));
    assert_eq!(said(&[codex(State::Done)], &[claude(State::Done)], true), None);
}

#[test]
fn of_several_the_heading_counts_none_whose_end_nobody_heard() {
    let mut page = page(WIDE, 2.);
    let mut heads = |states: [State; 3]| {
        let [codex, pi, claude] = states;
        tell(&mut page, 0, &[one(1, "codex", "Codex", codex), one(2, "pi", "Pi", pi), one(3, "claude", "Claude Code", claude)]);
        page.whole().map(|whole| (whole.words, whole.tail)).unwrap()
    };
    let (fell, unheard) = (|| State::Failed("There is no room on the disk".into()), || State::Failed(updates::UNHEARD.into()));
    assert_eq!(heads([State::Done, fell(), fell()]).0, "1 of 3 agents was updated");
    assert_eq!(heads([State::Done, fell(), unheard()]).0, "The updates of 3 agents have ended");
    assert_eq!(heads([State::Runs, fell(), unheard()]), ("Updating 3 agents".into(), "0 of 3 done, 1 failed".into()));
}

/// One agent is "it", several are "they".
#[test]
fn what_update_now_does_is_said_of_one_agent_and_of_several() {
    let mut page = page(WIDE, 2.);
    let mut tip = |at_work: usize| {
        tell(&mut page, 0, &[one(1, "codex", "Codex", State::Waits(at_work))]);
        page.deed_tip(&Spot::Going(Deed::Now, 0, 1)).unwrap()
    };
    assert_eq!((tip(1).as_str(), tip(2).as_str()), ("Updating now replaces the files it runs from", "Updating now replaces the files they run from"));
}

#[test]
fn a_tab_says_how_many_are_behind_there_and_the_one_beside_it_stays_as_they_go() {
    let behind = || Some(version("0.178.0", "0.179.0", "behind", "/usr/local/bin/x", "x update", true));
    let mut page = page(WIDE, 2.);
    page.sections[1].versions = true;
    page.sections[1].connection.keep("claude", None, behind());
    let tabs = |page: &Agents| -> Vec<(String, String)> {
        let told = page.describe(WIDE, 2.);
        let tab = |line: &str| line.strip_prefix("agents-tab ").and_then(|line| line.split_once(" | ")).map(|(place, title)| (place.split(' ').skip(1).take(4).collect::<Vec<_>>().join(" "), title.to_owned()));
        told.lines().filter_map(tab).collect()
    };
    let before = tabs(&page);
    assert_eq!(before.iter().map(|(_, title)| title.as_str()).collect::<Vec<_>>(), ["This Mac · 1", "studio · 1"]);
    // All updated here: the number goes, and nothing moves.
    page.sections[0].connection.keep("codex", None, None);
    let after = tabs(&page);
    assert_eq!(after.iter().map(|(_, title)| title.as_str()).collect::<Vec<_>>(), ["This Mac", "studio · 1"]);
    assert!(before.iter().zip(&after).all(|(one, other)| one.0 == other.0), "{before:?} {after:?}");
}

#[test]
fn who_is_left_out_of_all_is_named_once_all_are_updated_with_what_brings_it_back() {
    let mut page = page(WIDE, 2.);
    let left = |name: &str, why: Why| LeftOut { name: name.into(), why };
    page.left_out = vec![left("studio", Why::Earlier), left("attic", Why::Away)];
    // The chevron is there to say it before.
    assert!(page.lay_out(WIDE, 2.).rect(&page, &Spot::UpdateWhere).is_some());
    let notes = |page: &Agents| -> Vec<String> { page.describe(WIDE, 2.).lines().filter(|line| line.starts_with("agents-going-note ")).map(|line| line.split_once(" | ").unwrap().1.to_owned()).collect() };
    // One alone was updated: nobody is missing.
    tell(&mut page, 0, &[one(1, "codex", "Codex", State::Runs)]);
    assert!(notes(&page).is_empty());
    page.names_left = true;
    assert_eq!(notes(&page), ["studio has an older Moonship and is left out.", "attic is not connected and is left out."]);
    assert_eq!(buttons(&page, WIDE), ["Update Moonship"]);
    // However many are not there, it is one line, and so is an older one's.
    page.left_out.extend([left("barn", Why::Away), left("loft", Why::Away), left("box", Why::Earlier)]);
    assert_eq!(notes(&page), ["studio and box have an older Moonship and are left out.", "attic, barn and loft are not connected and are left out."]);
    let layout = page.lay_out(WIDE, 2.);
    let (spot, r) = layout.going.buttons.iter().find_map(|(spot, _, _, r)| matches!(spot, Spot::Moonship(_)).then_some((spot.clone(), *r))).unwrap();
    assert_eq!(spot, Spot::Moonship(vec!["studio".into(), "box".into()]));
    let said = |layout: &Layout| layout.going.lines.iter().filter(|(line, _)| matches!(line, Line::Note(_))).map(|(_, r)| *r).collect::<Vec<_>>();
    assert!(within(&r, &said(&layout)[0]), "{r:?} {:?}", said(&layout));
}

/// What the button does is told where it was pressed, also once the agents of
/// the other computers are through, and gives way to that computer's agents.
#[test]
fn a_moonship_that_is_updated_from_there_stays_in_sight_until_it_is_through() {
    let mut page = page(WIDE, 2.);
    let waker = Waker::default();
    let stands = |why: Why| vec![LeftOut { name: "studio".into(), why }];
    let note = |page: &Agents, size: (usize, usize)| page.describe(size, 2.).lines().find(|line| line.starts_with("agents-going-note ")).map(|line| line.split_once(" | ").unwrap().1.to_owned());
    page.names_left = true;
    page.left_out = stands(Why::Updates("Installing… 40 %".into()));
    tell(&mut page, 0, &[one(1, "codex", "Codex", State::Done)]);
    assert_eq!(note(&page, WIDE).as_deref(), Some("Moonship on studio · Installing… 40 %"));
    assert!(page.describe(WIDE, 2.).contains(" | Codex is updated to 0.179.0 on ") && buttons(&page, WIDE).is_empty());
    page.tend_going(&waker);
    assert!(page.well.is_none(), "it does not go by itself while that goes on");
    // Where it was not, it says why, in as many lines as that takes, and can be put away.
    page.left_out = stands(Why::Refused("There is no room for Moonship on studio. It needs 26 MB.".into()));
    for size in [WIDE, (960, 1280)] {
        assert_eq!(note(&page, size).as_deref(), Some("Moonship on studio was not updated. There is no room for Moonship on studio. It needs 26 MB."));
        assert_eq!(buttons(&page, size), ["Try Again"]);
        let layout = page.lay_out(size, 2.);
        assert!(layout.rect(&page, &Spot::Away).is_some() && layout.going.buttons.iter().all(|(.., r)| within(r, &layout.going.view)), "{size:?}");
    }
    // Through, only the line of the agents is left, which goes.
    page.left_out = Vec::new();
    assert_eq!(note(&page, WIDE), None);
    page.tend_going(&waker);
    assert!(page.well.is_some());
    // It is told as well where no agent was updated, in a block of its own.
    tell(&mut page, 0, &[]);
    assert_eq!(page.lay_out(WIDE, 2.).going.rect.height, 0);
    for why in [Why::Updates("Installing… 40 %".into()), Why::Refused("There is no room for Moonship on studio. It needs 26 MB.".into())] {
        page.left_out = stands(why);
        for size in [WIDE, (960, 1280)] {
            let layout = page.lay_out(size, 2.);
            let away = layout.rect(&page, &Spot::Away).unwrap();
            assert!(note(&page, size).unwrap().starts_with("Moonship on studio ") && within(&away, &layout.going.r#box), "{size:?}");
            assert!(layout.going.buttons.iter().all(|(.., r)| within(r, &layout.going.view) && r.x + r.width <= away.x), "{size:?}");
        }
    }
    page.press_away(&waker);
    assert_eq!(page.lay_out(WIDE, 2.).going.rect.height, 0);
}

/// The command in Search says what the button would.
#[test]
fn search_offers_what_the_button_would_do_while_nothing_goes_on() {
    let mut page = page(WIDE, 2.);
    assert_eq!(page.update_offer(), Some(("Update 1 Agent".into(), "Codex".into())));
    page.sections[1].versions = true;
    page.sections[1].connection.keep("claude", None, Some(version("0.178.0", "0.179.0", "behind", "/usr/local/bin/x", "x update", true)));
    assert_eq!(page.update_offer(), Some(("Update 2 Agents on 2 Computers".into(), "Codex, Claude Code".into())));
    tell(&mut page, 0, &[one(1, "codex", "Codex", State::Runs)]);
    assert_eq!(page.update_offer(), None);
}

#[test]
fn a_computer_that_is_lost_keeps_what_it_told_and_says_that_it_goes_on_there() {
    let mut page = page(WIDE, 2.);
    let waker = Waker::default();
    let told = updates::told(&[one(1, "claude", "Claude Code", State::Runs)]);
    assert!(page.hear(1, Some(&told), &waker) && !page.hear(1, Some(&told), &waker));
    assert!(page.turns() && page.under_way());
    assert!(page.hear(1, None, &waker) && !page.hear(1, None, &waker));
    assert!(!page.turns() && !page.under_way());
    let said = page.describe(WIDE, 2.);
    assert!(said.contains(" | studio is not connected. It goes on there.\n") && said.contains("button agents-updates-away "), "{said}");
    // One that Moonship reaches again by itself does not wait for a person.
    page.sections[1].wanted = true;
    assert!(page.describe(WIDE, 2.).contains(" | studio does not answer. It goes on there.\n"));
    // It neither failed nor is it done. Of several it is said once, in the
    // line of the computer's name, and nothing moves for it.
    tell(&mut page, 0, &[one(1, "codex", "Codex", State::Failed("The download failed".into()))]);
    let places = |page: &Agents| page.lay_out(WIDE, 2.).going.lines.iter().map(|(_, r)| (r.y, r.height)).collect::<Vec<_>>();
    let away = places(&page);
    let said = page.describe(WIDE, 2.);
    assert!(said.contains(" waits | Updating 2 agents on 2 computers | 0 of 2 done, 1 failed\n"), "{said}");
    assert!(said.contains(" | studio | Does not answer. Its updates go on there.\n") && said.contains(" waits | Claude Code | 0.178.0 → 0.179.0 | Updating to 0.179.0…\n"), "{said}");
    page.sections[1].lost = false;
    assert_eq!(places(&page), away);
    page.sections[1].lost = true;
    // And where all of them are there, after how many are done.
    tell(&mut page, 0, &[]);
    tell(&mut page, 1, &[one(1, "claude", "Claude Code", State::Done), one(2, "codex", "Codex", State::Runs)]);
    assert!(page.describe(WIDE, 2.).contains(" waits | Updating 2 agents on studio | 1 of 2 done. studio does not answer. The rest goes on there.\n"), "{}", page.describe(WIDE, 2.));
    // A narrow page says of it what matters most.
    let narrow = (960, 1400);
    page.inside = Some(Place::of(Settings::Profiles, narrow, 2.));
    assert!(page.describe(narrow, 2.).contains(" waits | Updating 2 agents | studio does not answer\n"), "{}", page.describe(narrow, 2.));
    page.inside = Some(Place::of(Settings::Profiles, WIDE, 2.));
    tell(&mut page, 1, &[one(1, "claude", "Claude Code", State::Runs)]);
    // Back again it tells how it went.
    assert!(page.hear(1, Some(&updates::told(&[one(1, "claude", "Claude Code", State::Done)])), &waker));
    assert!(page.describe(WIDE, 2.).contains("Claude Code is updated to 0.179.0 on studio"));
    // Put away while nothing is heard of it, it is told again once it is.
    let goes = updates::told(&[one(1, "claude", "Claude Code", State::Runs)]);
    assert!(page.hear(1, Some(&goes), &waker) && page.hear(1, None, &waker));
    page.press_away(&waker);
    assert_eq!(page.goings().count(), 0);
    assert!(page.hear(1, Some(&goes), &waker) && page.turns());
}

/// The page went on to offer what an update had just brought, where that was
/// over before the page heard a word of it.
#[test]
fn the_versions_are_read_anew_also_after_an_update_that_was_over_before_the_page_heard_of_it() {
    let mut page = page(WIDE, 2.);
    let waker = Waker::default();
    let of = |id: u32, state: State| one(id, "claude", "Claude Code", state);
    let mut asks = |entries: &[Entry]| {
        let since = Instant::now();
        assert!(page.hear(1, Some(&updates::told(entries)), &waker));
        let way = page.sections[1].connection.clone();
        let asks = way.asking_version("claude") || way.version_read_since("claude", since);
        assert!(crate::patience::comes(|| !way.asking_version("claude")));
        asks
    };
    assert!(asks(&[of(1, State::Done)]));
    // Not again for that one, nor while the next goes on.
    assert!(!asks(&[of(1, State::Done), of(2, State::Runs)]));
    assert!(asks(&[of(1, State::Done), of(2, State::Done)]));
    // Put away, they were over before. One that is gone while it went on
    // may have brought something.
    assert!(!asks(&[]));
    assert!(!asks(&[of(3, State::Runs)]));
    assert!(asks(&[]));
}

#[test]
fn a_program_behind_two_profiles_is_asked_for_once_and_called_by_its_agent() {
    let page = lab();
    let words = page.sections[0].asked(&["claude".into()]);
    let asked = Entry::from_asked(&words[0]).unwrap();
    assert_eq!((words.len(), asked.title.as_str(), asked.profiles.as_slice()), (1, "Claude Code", ["claude".to_owned(), "claude@work".to_owned()].as_slice()));
    // Both rows tell how it goes.
    let mut page = page;
    page.sections[0].keeps = true;
    tell(&mut page, 0, &[Entry { id: 1, state: State::Runs, ..asked }]);
    let said = page.describe(WIDE, 2.);
    assert_eq!(said.lines().filter(|line| line.starts_with("agents-account local.claude") && line.contains(" turns ")).count(), 2, "{said}");
}
